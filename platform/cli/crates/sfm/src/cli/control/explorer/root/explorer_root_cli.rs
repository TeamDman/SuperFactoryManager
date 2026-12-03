use crate::cli::control::explorer::root::add::ExplorerRootAddArgs;
use crate::cli::control::explorer::root::hoist::ExplorerRootHoistArgs;
use crate::cli::control::explorer::root::list::ExplorerRootListArgs;
use crate::cli::control::explorer::root::remove::ExplorerRootRemoveArgs;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ExplorerRootArgs {
    #[facet(args::subcommand)]
    pub command: ExplorerRootCommand,
}

impl ExplorerRootArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        self.command.invoke().await
    }
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum ExplorerRootCommand {
    /// List roots for every matched explorer.
    List(ExplorerRootListArgs),
    /// Add one canonical or native path as a root.
    Add(ExplorerRootAddArgs),
    /// Remove one canonical or native path from the roots.
    Remove(ExplorerRootRemoveArgs),
    /// Change single-root hoisting presentation.
    Hoist(ExplorerRootHoistArgs),
}

impl ExplorerRootCommand {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        match self {
            Self::List(args) => Box::pin(args.invoke()).await,
            Self::Add(args) => Box::pin(args.invoke()).await,
            Self::Remove(args) => Box::pin(args.invoke()).await,
            Self::Hoist(args) => Box::pin(args.invoke()).await,
        }
    }
}
