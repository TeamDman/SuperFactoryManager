use super::worker_memory_limit::spawn_memory_limited_worker;
use crate::cancellation::CancellationToken;
use std::env::current_exe;
use std::path::Path;
use std::process::Command;
use std::process::ExitStatus;
use std::thread::sleep;
use std::time::Duration;

pub(super) const WORKER_ENV: &str = "SFM_DEPENDENCY_SYMBOL_INDEX_WORKER_REQUEST";

pub(super) fn run_worker(
    request_path: &Path,
    cancellation_token: &CancellationToken,
) -> eyre::Result<Option<ExitStatus>> {
    let mut command = Command::new(current_exe()?);
    command.env(WORKER_ENV, request_path);
    let (mut child, _memory_limit) = spawn_memory_limited_worker(&mut command)?;
    loop {
        if let Some(status) = child.try_wait()? {
            if status.success() {
                return Ok(None);
            }
            return Ok(Some(status));
        }
        if cancellation_token.is_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            cancellation_token.bail_if_cancelled()?;
        }
        sleep(Duration::from_millis(25));
    }
}
