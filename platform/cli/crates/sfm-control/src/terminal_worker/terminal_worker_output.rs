/// The result of a completed JSON Lines worker session.
#[derive(Debug, PartialEq, Eq)]
pub struct TerminalWorkerOutput {
    pub exit_code: u8,
    pub accepted_touches: u32,
}
