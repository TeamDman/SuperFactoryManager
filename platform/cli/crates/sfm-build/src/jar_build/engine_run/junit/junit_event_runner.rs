use super::super::build_execution::execution_context::ExecutionContext;
use super::super::process::capture_process::run_command_capture_output;
use super::super::process::capture_process::trace_subprocess_bytes;
use super::junit_target_discovery::resolve_targeted_junit_classes;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::RunTestAction;
use crate::jar_build::RunTestOptions;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::cache_state_matches;
use crate::jar_build::engine::dedup_paths_preserve_order;
use crate::jar_build::engine::escape_argfile_arg;
use crate::jar_build::engine::input_fingerprint;
use crate::jar_build::engine::javac_executable;
use crate::jar_build::engine::join_classpath;
use crate::jar_build::engine::junit_inputs;
use crate::jar_build::engine::junit_runner_compile;
use crate::jar_build::engine::reset_cache_directory;
use crate::jar_build::engine::write_cache_state;
use crate::jar_build::java_mitigation;
use crate::jar_build::java_trust::JavaTrust;
use eyre::Context as _;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

pub(super) const JUNIT_EVENT_RUNNER_MAIN_CLASS: &str = "dev.teamdman.sfm.toolchain.SfmJUnitRunner";

const JUNIT_EVENT_RUNNER_SOURCE: &str = include_str!("../../junit_event_runner.java");

fn prepare_junit_runner_compilation(
    context: &ExecutionContext<'_>,
    console: &Path,
    source: &Path,
    classes: &Path,
    prepared_junit: Option<&junit_inputs::PreparedJunitInputs>,
) -> eyre::Result<junit_runner_compile::JunitRunnerCompile> {
    if let Some(prepared) = prepared_junit {
        junit_inputs::PreparedJunitInputs::recheck(context.plan, &context.cancellation_token)?;
        eyre::ensure!(
            prepared.console() == console,
            "JUnit runner console differs from its checked selection"
        );
    }
    junit_runner_compile::JunitRunnerCompile::prepare(
        console,
        source,
        classes,
        context.plan.java_release,
        context.plan.java.major_version,
    )
}

pub(super) fn compile_junit_event_runner(
    context: &ExecutionContext<'_>,
    console_launcher: &Path,
    prepared_junit: Option<&junit_inputs::PreparedJunitInputs>,
) -> eyre::Result<PathBuf> {
    context.bail_if_cancelled()?;
    let runner_root = context.plan.cache_dir.join("junit-runner");
    let source_dir = runner_root
        .join("src")
        .join("dev")
        .join("teamdman")
        .join("sfm")
        .join("toolchain");
    let source_file = source_dir.join("SfmJUnitRunner.java");
    let classes_dir = runner_root.join("classes");
    fs::create_dir_all(&source_dir)?;
    write_file_if_changed(&source_file, JUNIT_EVENT_RUNNER_SOURCE.as_bytes())?;

    let argfile = runner_root.join("javac-junit-runner.args");
    let compilation = prepare_junit_runner_compilation(
        context,
        console_launcher,
        &source_file,
        &classes_dir,
        prepared_junit,
    )?;
    compilation.write_argfile(context, &argfile)?;
    let fingerprint = input_fingerprint(
        context,
        "javac-junit-runner",
        &[
            source_file.clone(),
            argfile.clone(),
            console_launcher.to_path_buf(),
        ],
        &[
            context.plan.java.cache_identity(),
            context.plan.java_release.to_string(),
        ],
    )?;
    let state_path = runner_root.join("javac-junit-runner.inputs.sha1");
    if cache_state_matches(context, &state_path, &fingerprint, &[&classes_dir])? {
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "javac junit-runner: reused cached outputs at {}",
            classes_dir.display()
        );
        return Ok(classes_dir);
    }

    reset_cache_directory(&context.plan.cache_dir, &classes_dir)?;
    if prepared_junit.is_some() {
        junit_inputs::PreparedJunitInputs::recheck(context.plan, &context.cancellation_token)?;
    }
    compilation.recheck()?;
    let mut command = Command::new(javac_executable(&context.plan.java));
    context.plan.host.configure_java_process(&mut command);
    let java_trust = context.plan.java_trust.configure_java(
        &mut command,
        true,
        context.plan.java.major_version,
    )?;
    command.arg(format!("@{}", argfile.display()));
    let output = run_command_capture_output(
        &context.cancellation_token,
        &mut command,
        "javac-junit-runner",
    )
    .wrap_err("Failed to run javac for SFM JUnit event runner")?;
    JavaTrust::recheck_optional(java_trust.as_deref())?;
    compilation.recheck()?;
    trace_subprocess_bytes(
        context.plan,
        "java-tool",
        "javac-junit-runner",
        "stdout",
        &output.stdout,
    );
    trace_subprocess_bytes(
        context.plan,
        "java-tool",
        "javac-junit-runner",
        "stderr",
        &output.stderr,
    );
    let log_path = runner_root.join("javac-junit-runner.log");
    let mut log = Vec::new();
    log.extend_from_slice(b"--- stdout ---\n");
    log.extend_from_slice(&output.stdout);
    log.extend_from_slice(b"\n--- stderr ---\n");
    log.extend_from_slice(&output.stderr);
    fs::write(&log_path, log)
        .wrap_err_with(|| format!("Failed to write {}", log_path.display()))?;
    if output.cancelled {
        eyre::bail!(
            "javac junit-runner was cancelled by Ctrl+C. See {}",
            log_path.display()
        );
    }
    if !output.status.success() {
        eyre::bail!(
            "javac junit-runner failed with {}. See {}",
            output.status,
            log_path.display()
        );
    }
    write_cache_state(&state_path, &fingerprint)?;
    Ok(classes_dir)
}

fn write_file_if_changed(path: &Path, bytes: &[u8]) -> eyre::Result<()> {
    if path.is_file() && fs::read(path).is_ok_and(|existing| existing == bytes) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, bytes).wrap_err_with(|| format!("Failed to write {}", path.display()))
}

pub(in crate::jar_build::engine) fn build_junit_runtime_classpath(
    project_root: &Path,
    minecraft_resources: PathBuf,
    dependencies: impl IntoIterator<Item = PathBuf>,
) -> Vec<PathBuf> {
    let mut classpath = vec![
        project_root.join("test").join("classes"),
        project_root.join("test").join("resources"),
        project_root.join("staged-resources"),
        project_root.join("classes"),
        minecraft_resources,
    ];
    classpath.extend(dependencies);
    dedup_paths_preserve_order(classpath)
}

pub(in crate::jar_build::engine) fn write_junit_runner_argfile(
    argfile: &Path,
    command_classpath: &[PathBuf],
    test_classes_dir: &Path,
    test_source_root: &Path,
    test_options: &RunTestOptions,
    host: Option<&MinecraftToolchainEnvironment>,
) -> eyre::Result<()> {
    if let Some(parent) = argfile.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut args = Vec::new();
    java_mitigation::prepend_java4shell_mitigation_args(&mut args, host);
    args.extend([
        "-cp".to_string(),
        join_classpath(command_classpath),
        JUNIT_EVENT_RUNNER_MAIN_CLASS.to_string(),
        "--mode".to_string(),
        match test_options.action {
            RunTestAction::Run => "run".to_string(),
            RunTestAction::List => "list".to_string(),
            RunTestAction::Compile => "compile".to_string(),
        },
        "--classpath-root".to_string(),
        test_classes_dir.display().to_string(),
        "--source-root".to_string(),
        test_source_root.display().to_string(),
    ]);
    if let Some(filter) = test_options
        .filter
        .as_ref()
        .filter(|filter| !filter.trim().is_empty())
    {
        args.extend(["--filter".to_string(), filter.clone()]);
        let selected_classes =
            resolve_targeted_junit_classes(test_source_root, test_classes_dir, filter);
        tracing::debug!(
            target: ENGINE_TRACE_TARGET,
            filter = %filter,
            targeted_classes = selected_classes.len(),
            "Resolved targeted JUnit test classes"
        );
        for class_name in selected_classes {
            args.extend(["--select-class".to_string(), class_name]);
        }
    }
    fs::write(
        argfile,
        args.into_iter()
            .map(escape_argfile_arg)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .wrap_err_with(|| format!("Failed to write {}", argfile.display()))
}
