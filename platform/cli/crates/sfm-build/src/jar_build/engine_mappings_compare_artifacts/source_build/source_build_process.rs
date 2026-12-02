use crate::cancellation::CancellationToken;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_run::run_command_capture_output;
use std::process::Command;
use tracing::debug;

pub(super) fn run_source_build_process(
    cancellation_token: &CancellationToken,
    command: &mut Command,
    process_name: &str,
) -> eyre::Result<()> {
    let output = run_command_capture_output(cancellation_token, command, process_name)?;
    if !output.stdout.is_empty() {
        debug!(target: ENGINE_TRACE_TARGET,
            process = process_name,
            stream = "stdout",
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
    }
    if !output.stderr.is_empty() {
        debug!(target: ENGINE_TRACE_TARGET,
            process = process_name,
            stream = "stderr",
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    if output.cancelled {
        eyre::bail!("{process_name} was cancelled");
    }
    if !output.status.success() {
        eyre::bail!(
            "{process_name} failed with status {}\nstdout:\n{}\nstderr:\n{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(())
}
