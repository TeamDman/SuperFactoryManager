pub mod cli;
pub mod client;
pub mod discovery;
pub mod explorer;
pub mod output;
pub mod protocol;
pub mod spatial;
pub mod terminal_worker;

/// Dispatch a live-game control command on the caller's Tokio runtime.
///
/// # Errors
///
/// Returns an error when discovery, transport, or command execution fails.
pub async fn invoke_command(command: cli::Command) -> eyre::Result<output::CliOutput> {
    command.invoke().await
}
