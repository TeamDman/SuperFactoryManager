use super::ExplorerSortCommand;
use crate::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ExplorerSortArgs {
    #[facet(args::subcommand)]
    pub command: ExplorerSortCommand,
}

impl ExplorerSortArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        self.command.invoke().await
    }
}
