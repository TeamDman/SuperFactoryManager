use super::launch_output_mode::LaunchOutputMode;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use eyre::Context as _;
use std::fmt::Write as _;
use std::fs;
use std::fs::File;
use std::io;
use std::io::BufRead as _;
use std::io::BufReader;
use std::io::Read;
use std::io::Write as _;
use std::path::Path;
use std::process::ExitStatus;
use std::sync::Arc;
use std::sync::Mutex;
use std::thread;

pub(super) fn prepare_launch_log_file(
    output_mode: LaunchOutputMode,
    argfile: &Path,
    working_dir: &Path,
    log_path: &Path,
) -> eyre::Result<Option<Arc<Mutex<File>>>> {
    if output_mode == LaunchOutputMode::Terminal {
        return Ok(None);
    }

    let mut log = File::create(log_path)
        .wrap_err_with(|| format!("Failed to create {}", log_path.display()))?;
    writeln!(log, "argfile={}", argfile.display())?;
    writeln!(log, "working_dir={}", working_dir.display())?;
    writeln!(log)?;
    tracing::info!(target: ENGINE_TRACE_TARGET,
        "Minecraft JVM output will be written to {}",
        log_path.display()
    );
    Ok(Some(Arc::new(Mutex::new(log))))
}

#[expect(
    clippy::too_many_arguments,
    reason = "The launch footer records the child process outcome and its launch context."
)]
pub(super) fn finish_launch_log(
    output_mode: LaunchOutputMode,
    launch_log: Option<Arc<Mutex<File>>>,
    log_path: &Path,
    argfile: &Path,
    working_dir: &Path,
    status: ExitStatus,
    timed_out: bool,
    cancelled: bool,
    combined: &str,
) -> eyre::Result<()> {
    match output_mode {
        LaunchOutputMode::Terminal => {
            let mut log = String::new();
            writeln!(log, "status={status}")?;
            writeln!(log, "timed_out={timed_out}")?;
            writeln!(log, "cancelled={cancelled}")?;
            writeln!(log, "argfile={}", argfile.display())?;
            writeln!(log, "working_dir={}", working_dir.display())?;
            writeln!(log)?;
            log.push_str(combined);
            fs::write(log_path, log)
                .wrap_err_with(|| format!("Failed to write {}", log_path.display()))?;
        }
        LaunchOutputMode::LogFile => {
            let launch_log =
                launch_log.ok_or_else(|| eyre::eyre!("Missing launch log file handle"))?;
            let mut log = launch_log
                .lock()
                .map_err(|_poisoned| eyre::eyre!("Launch log file lock was poisoned"))?;
            writeln!(log)?;
            writeln!(log, "status={status}")?;
            writeln!(log, "timed_out={timed_out}")?;
            writeln!(log, "cancelled={cancelled}")?;
            log.flush()?;
            tracing::info!(target: ENGINE_TRACE_TARGET, "Minecraft JVM output written to {}", log_path.display());
        }
    }
    Ok(())
}

#[tracing::instrument(
    target = ENGINE_TRACE_TARGET,
    level = "info",
    skip_all,
    fields(branch = %branch)
)]
pub(super) fn read_launch_stream<R>(
    stream: R,
    branch: &str,
    source: &'static str,
    process: &str,
    stream_name: &'static str,
    output_mode: LaunchOutputMode,
    launch_log: Option<Arc<Mutex<File>>>,
) -> io::Result<String>
where
    R: Read,
{
    let mut captured = String::new();
    match launch_log {
        Some(launch_log) => {
            for line in BufReader::new(stream).lines() {
                let line = line?;
                if output_mode == LaunchOutputMode::Terminal {
                    trace_subprocess_line(source, process, stream_name, &line);
                }
                write_launch_log_line(&launch_log, &line)?;
                captured.push_str(&line);
                captured.push('\n');
            }
        }
        None => {
            for line in BufReader::new(stream).lines() {
                let line = line?;
                if output_mode == LaunchOutputMode::Terminal {
                    trace_subprocess_line(source, process, stream_name, &line);
                }
                captured.push_str(&line);
                captured.push('\n');
            }
        }
    }
    Ok(captured)
}

fn write_launch_log_line(launch_log: &Arc<Mutex<File>>, line: &str) -> io::Result<()> {
    let mut log = launch_log
        .lock()
        .map_err(|_poisoned| io::Error::other("launch log file lock was poisoned"))?;
    writeln!(log, "{line}")?;
    Ok(())
}

pub(super) fn join_launch_stream(
    handle: thread::JoinHandle<io::Result<String>>,
    name: &str,
) -> eyre::Result<String> {
    handle
        .join()
        .map_err(|_panic| eyre::eyre!("Launch {name} reader thread panicked"))?
        .wrap_err_with(|| format!("Failed to read launch {name}"))
}

pub(in crate::jar_build::engine) fn trace_subprocess_line(
    source: &'static str,
    process: &str,
    stream: &'static str,
    line: &str,
) {
    if source == "java-tool" {
        // Tool stdout/stderr is preserved byte-for-byte in its console.log.
        // Decompilers emit enormous TRACE streams; routine INFO progress must
        // not duplicate every line into both the host console and JSON log.
        tracing::debug!(target: ENGINE_TRACE_TARGET, source, process = %process, stream, "{line}");
        return;
    }
    tracing::info!(target: ENGINE_TRACE_TARGET,
        source,
        process = %process,
        stream,
        "{line}"
    );
}
