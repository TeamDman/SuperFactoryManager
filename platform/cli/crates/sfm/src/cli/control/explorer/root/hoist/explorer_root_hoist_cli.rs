use crate::cli::control::explorer::root::hoist::set::ExplorerRootHoistSetArgs;
use crate::cli::output::CliOutput;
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

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum ExplorerRootHoistCommand {
    /// Set idempotent single-root presentation to `auto` or `show-roots`.
    Set(ExplorerRootHoistSetArgs),
}

impl ExplorerRootHoistCommand {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        match self {
            Self::Set(args) => args.invoke().await,
        }
    }
}
