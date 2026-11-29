use super::ExplorerNodeCommand;
use crate::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ExplorerNodeArgs {
    #[facet(args::subcommand)]
    pub command: ExplorerNodeCommand,
}

impl ExplorerNodeArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        self.command.invoke().await
    }
}
