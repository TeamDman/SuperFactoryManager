use super::TerminalCommand;
use super::worker::TerminalWorkerArgs;
use crate::output::CliOutput;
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
