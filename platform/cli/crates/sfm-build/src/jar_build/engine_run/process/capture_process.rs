use super::cancellable_output::CancellableOutput;
use super::launch_streaming::trace_subprocess_line;
use super::process_spawn_report::ProcessSpawnReport;
use super::process_spawn_report::observe_process_spawn_result;
use crate::cancellation::CancellationToken;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use eyre::Context as _;
use std::fs;
use std::io;
use std::io::Read;
use std::io::Write as _;
use std::path::Path;
use std::process::Child;
use std::process::Command;
use std::process::Stdio;
use std::thread;
use std::time::Duration;

pub(in crate::jar_build::engine) fn run_command_capture_output(
    cancellation_token: &CancellationToken,
    command: &mut Command,
    process_name: &str,
) -> eyre::Result<CancellableOutput> {
    run_command_capture_output_observing_spawn(cancellation_token, command, process_name, |_| {})
}

pub(in crate::jar_build::engine::engine_run) fn run_command_capture_output_observing_spawn(
    cancellation_token: &CancellationToken,
    command: &mut Command,
    process_name: &str,
    observer: impl FnOnce(&ProcessSpawnReport),
) -> eyre::Result<CancellableOutput> {
    cancellation_token.bail_if_cancelled()?;
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = observe_process_spawn_result(command.spawn(), Child::id, observer)
        .wrap_err_with(|| format!("Failed to spawn {process_name}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| eyre::eyre!("Failed to capture {process_name} stdout"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| eyre::eyre!("Failed to capture {process_name} stderr"))?;
    let stdout_thread = thread::spawn(move || read_stream_bytes(stdout));
    let stderr_thread = thread::spawn(move || read_stream_bytes(stderr));
    let mut cancelled = false;
    let status = loop {
        if let Some(status) = child
            .try_wait()
            .wrap_err_with(|| format!("Failed to poll {process_name}"))?
        {
            break status;
        }
        if cancellation_token.is_cancelled() {
            cancelled = true;
            tracing::warn!(target: ENGINE_TRACE_TARGET,
                process = process_name,
                "Cancellation requested; killing JVM child"
            );
            kill_child_for_cancellation(&mut child, process_name)?;
            break child
                .wait()
                .wrap_err_with(|| format!("Failed to wait for cancelled {process_name}"))?;
        }
        thread::sleep(Duration::from_millis(250));
    };
    Ok(CancellableOutput {
        status,
        stdout: join_output_stream(stdout_thread, process_name, "stdout")?,
        stderr: join_output_stream(stderr_thread, process_name, "stderr")?,
        cancelled,
    })
}

pub(super) fn kill_child_for_cancellation(
    child: &mut Child,
    process_name: &str,
) -> eyre::Result<()> {
    match child.kill() {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::InvalidInput => Ok(()),
        Err(error) => {
            Err(error).wrap_err_with(|| format!("Failed to kill cancelled {process_name}"))
        }
    }
}

fn read_stream_bytes<R>(mut stream: R) -> io::Result<Vec<u8>>
where
    R: Read,
{
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn join_output_stream(
    handle: thread::JoinHandle<io::Result<Vec<u8>>>,
    process_name: &str,
    stream_name: &str,
) -> eyre::Result<Vec<u8>> {
    handle
        .join()
        .map_err(|_panic| eyre::eyre!("{process_name} {stream_name} reader thread panicked"))?
        .wrap_err_with(|| format!("Failed to read {process_name} {stream_name}"))
}

pub(in crate::jar_build::engine) fn trace_subprocess_bytes(
    plan: &BuildPlan,
    source: &'static str,
    process: &str,
    stream: &'static str,
    bytes: &[u8],
) {
    let _span =
        tracing::info_span!(target: ENGINE_TRACE_TARGET, "forward_subprocess_bytes", branch = %plan.target_label()).entered();
    let content = String::from_utf8_lossy(bytes);
    for line in content.lines() {
        trace_subprocess_line(source, process, stream, line);
    }
}

pub(in crate::jar_build::engine::engine_run) fn write_java_tool_console_log(
    log_path: &Path,
    tool_id: &str,
    main_class: &str,
    duration_ms: u128,
    classpath_arg: &str,
    args: &[String],
    output: &CancellableOutput,
) -> eyre::Result<()> {
    let mut log = Vec::new();
    writeln!(
        log,
        "tool={tool_id}\nmain={main_class}\nstatus={}\ncancelled={}\nduration_ms={}\nclasspath={}\nargs={:?}\n",
        output.status, output.cancelled, duration_ms, classpath_arg, args
    )?;
    log.extend_from_slice(b"\n--- stdout ---\n");
    log.extend_from_slice(&output.stdout);
    log.extend_from_slice(b"\n--- stderr ---\n");
    log.extend_from_slice(&output.stderr);
    fs::write(log_path, log).wrap_err_with(|| format!("Failed to write {}", log_path.display()))
}
