use super::ExplorerGroupCommand;
use crate::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ExplorerGroupArgs {
    #[facet(args::subcommand)]
    pub command: ExplorerGroupCommand,
}

impl ExplorerGroupArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        self.command.invoke().await
    }
}
