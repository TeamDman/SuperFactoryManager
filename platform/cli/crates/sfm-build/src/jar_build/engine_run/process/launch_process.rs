use super::super::build_execution::execution_context::ExecutionContext;
use super::capture_process::kill_child_for_cancellation;
use super::launch_output::LaunchOutput;
use super::launch_output_mode::launch_output_mode;
use super::launch_streaming::finish_launch_log;
use super::launch_streaming::join_launch_stream;
use super::launch_streaming::prepare_launch_log_file;
use super::launch_streaming::read_launch_stream;
use crate::jar_build::diagnostic_launch_gate::DiagnosticLaunchGate;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::run_launch_policy::RunLaunchPolicy;
use crate::jar_build::launch_argument_file;
use crate::jar_build::runtime_session::RuntimeSession;
use crate::window_video_capture::RunningWindowVideoCapture;
use crate::window_video_capture::WindowCaptureTarget;
use crate::window_video_capture::WindowVideoCaptureReceipt;
use eyre::Context as _;
use sfm_core::cancellation::CancellationToken;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Child;
use std::thread;
use std::time::Duration;
use std::time::Instant;

#[tracing::instrument(
    target = ENGINE_TRACE_TARGET,
    level = "info",
    skip_all,
    fields(
        branch = %context.plan.target_label(),
        mc = %context.plan.minecraft_version,
        java = %context.plan.java.executable.display(),
        argfile = %argfile.display(),
        working_dir = %working_dir.display(),
        env_vars = env.len(),
        timeout_seconds = policy.timeout.map_or(0, |timeout| timeout.as_secs()),
    )
)]
#[expect(
    clippy::too_many_lines,
    reason = "Keep owned launch, cancellation and final shared-input admission in one lifecycle."
)]
pub(in crate::jar_build::engine::engine_run) fn run_launch_command(
    context: &ExecutionContext<'_>,
    session: &RuntimeSession,
    argfile: &Path,
    working_dir: &Path,
    env: &BTreeMap<String, String>,
    log_path: &Path,
    policy: RunLaunchPolicy<'_>,
) -> eyre::Result<LaunchOutput> {
    let RunLaunchPolicy {
        timeout,
        diagnostic_launch_gate,
        video_recording,
    } = policy;
    let plan = context.plan;
    let cancellation_token = &context.cancellation_token;
    plan.recheck_named_inputs()?;
    plan.recheck_named_sdk_strict()?;
    cancellation_token.bail_if_cancelled()?;
    if let Some(parent) = log_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let output_mode = launch_output_mode();
    let launch_log = prepare_launch_log_file(output_mode, argfile, working_dir, log_path)?;
    let gate = diagnostic_launch_gate
        .map(|root| {
            DiagnosticLaunchGate::ready(root, &session.receipt, &plan.java.executable, argfile)
        })
        .transpose()?;
    if let Some(gate) = &gate {
        gate.wait_for_release(cancellation_token)?;
    }
    if let Err(error) = cancellation_token.bail_if_cancelled() {
        if let Some(gate) = &gate {
            let _ = gate.record_abort(&error.to_string());
        }
        return Err(error);
    }
    context.recheck_compiler_image()?;
    let spawn_attempt_utc = chrono::Utc::now();
    // Preserve the source argfile; keep any short Windows copy until JVM exit.
    let (mut child, _launch_argfile_copy) = match spawn_owned_session_child(
        session,
        &plan.java.executable,
        argfile,
        working_dir,
        env,
    ) {
        Ok(spawned) => spawned,
        Err(error) => {
            if let Some(gate) = &gate {
                let _ = gate.record_abort(&format!("JVM spawn failed: {error:#}"));
            }
            return Err(error);
        }
    };
    if let Some(gate) = &gate
        && let Err(error) = gate.record_spawn(spawn_attempt_utc, child.id())
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error.wrap_err("Cannot record diagnostic JVM spawn"));
    }
    let video_recorder = match video_recording {
        Some(options) => match RunningWindowVideoCapture::start(
            WindowCaptureTarget::Pid(child.id()),
            options.clone(),
            CancellationToken::clone(cancellation_token),
        ) {
            Ok(recorder) => Some(recorder),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error.wrap_err("Cannot start window video recording"));
            }
        },
        None => None,
    };

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| eyre::eyre!("Failed to capture launch stdout"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| eyre::eyre!("Failed to capture launch stderr"))?;
    let stdout_branch = plan.target_label();
    let stderr_branch = plan.target_label();
    let stdout_launch_log = launch_log.clone();
    let stderr_launch_log = launch_log.clone();
    let stdout_thread = thread::spawn(move || {
        read_launch_stream(
            stdout,
            &stdout_branch,
            "minecraft",
            "minecraft",
            "stdout",
            output_mode,
            stdout_launch_log,
        )
    });
    let stderr_thread = thread::spawn(move || {
        read_launch_stream(
            stderr,
            &stderr_branch,
            "minecraft",
            "minecraft",
            "stderr",
            output_mode,
            stderr_launch_log,
        )
    });
    let started = Instant::now();
    let mut timed_out = false;
    let mut cancelled = false;
    let status = loop {
        if let Some(status) = child.try_wait().wrap_err("Failed to poll launched JVM")? {
            break status;
        }
        if cancellation_token.is_cancelled() {
            cancelled = true;
            tracing::warn!(target: ENGINE_TRACE_TARGET, "Cancellation requested; killing launched Minecraft JVM");
            kill_child_for_cancellation(&mut child, "launched Minecraft JVM")?;
            break child
                .wait()
                .wrap_err("Failed to wait for cancelled launched JVM")?;
        }
        if let Some(timeout) = timeout
            && started.elapsed() >= timeout
        {
            timed_out = true;
            child
                .kill()
                .wrap_err("Failed to kill timed-out launched JVM")?;
            break child
                .wait()
                .wrap_err("Failed to wait for timed-out launched JVM")?;
        }
        thread::sleep(Duration::from_millis(250));
    };
    finish_video_recording(video_recorder);
    if let Err(error) = session.slot.record_child_exited() {
        tracing::warn!(target: ENGINE_TRACE_TARGET,
            owner_id = %session.slot.owner_id,
            error = %error,
            "Cannot clear exited child from runtime slot owner metadata"
        );
    }
    let stdout_text = join_launch_stream(stdout_thread, "stdout")?;
    let stderr_text = join_launch_stream(stderr_thread, "stderr")?;
    let combined = format!("{stdout_text}{stderr_text}");
    finish_launch_log(
        output_mode,
        launch_log,
        log_path,
        argfile,
        working_dir,
        status,
        timed_out,
        cancelled,
        &combined,
    )?;
    Ok(LaunchOutput {
        status,
        combined,
        timed_out,
        cancelled,
    })
}

fn finish_video_recording(recorder: Option<RunningWindowVideoCapture>) {
    let Some(recorder) = recorder else {
        return;
    };
    match recorder.stop_and_finish() {
        Ok(receipt) => {
            tracing::info!(target: ENGINE_TRACE_TARGET,
                output = %receipt.output_path,
                width = receipt.width,
                height = receipt.height,
                fps = receipt.fps,
                frames_captured = receipt.frames_captured,
                frames_written = receipt.frames_written,
                duration_ms = receipt.duration_ms,
                bytes = receipt.bytes,
                sha256 = %receipt.sha256,
                "window video recording complete"
            );
            if let Err(error) = write_capture_receipt(&receipt) {
                tracing::warn!(target: ENGINE_TRACE_TARGET, %error,
                    "Cannot write window video capture receipt"
                );
            }
        }
        Err(error) => {
            tracing::warn!(target: ENGINE_TRACE_TARGET, %error, "Window video recording failed");
        }
    }
}

fn write_capture_receipt(receipt: &WindowVideoCaptureReceipt) -> eyre::Result<()> {
    let video_path = Path::new(&receipt.output_path);
    let file_name = video_path
        .file_name()
        .ok_or_else(|| eyre::eyre!("video output path has no file name"))?;
    let mut receipt_name = file_name.to_os_string();
    receipt_name.push(".capture.json");
    let receipt_path = video_path.with_file_name(receipt_name);
    fs::write(&receipt_path, facet_json::to_string_pretty(receipt)?)?;
    tracing::info!(target: ENGINE_TRACE_TARGET,
        path = %receipt_path.display(),
        "window video capture receipt written"
    );
    Ok(())
}

fn spawn_owned_session_child(
    session: &RuntimeSession,
    java: &Path,
    argfile: &Path,
    working_dir: &Path,
    env: &BTreeMap<String, String>,
) -> eyre::Result<(Child, Option<tempfile::NamedTempFile>)> {
    session.slot.record_spawn_pending()?;
    let (mut child, launch_argfile_copy) =
        match launch_argument_file::spawn(java, argfile, working_dir, env) {
            Ok(owned) => owned,
            Err(error) => {
                if let Err(clear_error) = session.slot.clear_spawn_pending() {
                    return Err(error
                        .wrap_err(format!("Cannot clear failed-spawn intent: {clear_error:#}")));
                }
                return Err(error);
            }
        };
    if let Err(error) = session.slot.record_child(child.id()) {
        let _ = child.kill();
        if child.wait().is_ok()
            && let Err(clear_error) = session.slot.clear_spawn_pending()
        {
            return Err(error.wrap_err(format!(
                "Child exited but spawn intent could not be cleared: {clear_error:#}"
            )));
        }
        return Err(error.wrap_err("Cannot bind launched JVM to its persistent runtime slot"));
    }
    Ok((child, launch_argfile_copy))
}
