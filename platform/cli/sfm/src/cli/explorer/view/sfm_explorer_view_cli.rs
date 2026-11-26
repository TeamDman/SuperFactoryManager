use super::ExplorerViewCommand;
use crate::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ExplorerViewArgs {
    #[facet(args::subcommand)]
    pub command: ExplorerViewCommand,
}

impl ExplorerViewArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        self.command.invoke().await
    }
}
