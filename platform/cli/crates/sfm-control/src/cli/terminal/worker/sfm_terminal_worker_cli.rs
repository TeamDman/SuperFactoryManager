use crate::output::CliOutput;
use crate::terminal_worker;
use facet::Facet;

#[derive(Debug, Facet)]
pub struct TerminalWorkerArgs;

impl TerminalWorkerArgs {
    pub(crate) fn invoke() -> eyre::Result<CliOutput> {
        terminal_worker::invoke()
    }
}
