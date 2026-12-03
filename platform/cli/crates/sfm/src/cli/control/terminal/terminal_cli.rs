use super::worker::TerminalWorkerArgs;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct TerminalArgs {
    #[facet(args::subcommand)]
    pub command: TerminalCommand,
}

impl TerminalArgs {
    pub(crate) fn invoke(self) -> eyre::Result<CliOutput> {
        match self.command {
            TerminalCommand::Worker(_) => TerminalWorkerArgs::invoke(),
        }
    }
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum TerminalCommand {
    /// Exchange version-1 JSON Lines on stdin/stdout, with ready, ack, render and bye records.
    /// Accept {"version":1,"type":"touch","id":1,"u":0.5,"v":0.5} or {"version":1,"type":"quit","id":2}.
    /// Input lines are limited to 1024 bytes and 4096 commands.
    /// UV coordinates must be finite numbers in 0..1. No prompts or shell commands are interpreted.
    /// Output is always compact JSON Lines, regardless of --output-format.
    Worker(TerminalWorkerArgs),
}
