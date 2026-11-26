use crate::cli::explorer::root::add::ExplorerRootAddArgs;
use crate::cli::explorer::root::hoist::ExplorerRootHoistArgs;
use crate::cli::explorer::root::list::ExplorerRootListArgs;
use crate::cli::explorer::root::remove::ExplorerRootRemoveArgs;
use crate::output::CliOutput;
use facet::Facet;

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
            Self::List(args) => args.invoke().await,
            Self::Add(args) => args.invoke().await,
            Self::Remove(args) => args.invoke().await,
            Self::Hoist(args) => args.invoke().await,
        }
    }
}
