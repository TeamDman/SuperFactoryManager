use super::ExplorerRootHoistCommand;
use crate::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ExplorerRootHoistArgs {
    #[facet(args::subcommand)]
    pub command: ExplorerRootHoistCommand,
}

impl ExplorerRootHoistArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        self.command.invoke().await
    }
}
