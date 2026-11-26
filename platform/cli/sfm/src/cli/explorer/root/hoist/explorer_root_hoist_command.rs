use crate::cli::explorer::root::hoist::set::ExplorerRootHoistSetArgs;
use crate::output::CliOutput;
use facet::Facet;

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
