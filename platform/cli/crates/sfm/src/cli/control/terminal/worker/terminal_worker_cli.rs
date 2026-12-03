use crate::cli::output::CliOutput;
use facet::Facet;
use sfm_control::terminal_worker::TerminalWorkerRequest;
use std::io::stdin;
use std::io::stdout;

#[derive(Debug, Facet)]
pub struct TerminalWorkerArgs;

impl TerminalWorkerArgs {
    pub(crate) fn invoke() -> eyre::Result<CliOutput> {
        let report =
            TerminalWorkerRequest::default().execute(&mut stdin().lock(), &mut stdout().lock())?;
        Ok(CliOutput::silent(report.exit_code))
    }
}
