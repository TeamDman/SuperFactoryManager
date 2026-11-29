use super::CancellationToken;
use eyre::Context as _;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use std::fs::File;
use std::io::Read;
use std::io::Seek;
use std::process::Command;
use std::process::Stdio;
use std::thread;
use std::time::Duration;
use std::time::Instant;

#[tracing::instrument(skip_all, fields(executable = ?command.get_program()))]
pub(super) fn run_jdk(
    command: &mut Command,
    cancellation: &CancellationToken,
    timeout: Duration,
) -> Result<Vec<u8>> {
    const LIMIT: u64 = 64 * 1024 * 1024;
    cancellation.bail_if_cancelled()?;
    let mut stdout = tempfile::tempfile()?;
    let mut stderr = tempfile::tempfile()?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?)
        .spawn()
        .wrap_err_with(|| format!("Starting {}", command.get_program().to_string_lossy()))?;
    let started = Instant::now();
    let bounded = |s: &File| s.metadata().map(|m| m.len() <= LIMIT);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancellation.is_cancelled()
            || started.elapsed() >= timeout
            || !bounded(&stdout)?
            || !bounded(&stderr)?
        {
            let _ = child.kill();
            child.wait()?;
            cancellation.bail_if_cancelled()?;
            bail!(
                "{} exceeded its time or output limit",
                command.get_program().to_string_lossy()
            );
        }
        thread::sleep(Duration::from_millis(20));
    };
    ensure!(
        bounded(&stdout)? && bounded(&stderr)?,
        "JDK output exceeded 64 MiB"
    );
    if !status.success() {
        let mut message = Vec::new();
        stderr.rewind()?;
        stderr.take(16 * 1024).read_to_end(&mut message)?;
        stdout.rewind()?;
        stdout.take(16 * 1024).read_to_end(&mut message)?;
        bail!(
            "{} exited with {status}: {}",
            command.get_program().to_string_lossy(),
            String::from_utf8_lossy(&message)
        );
    }
    stdout.rewind()?;
    let mut output = Vec::new();
    stdout.read_to_end(&mut output)?;
    Ok(output)
}
