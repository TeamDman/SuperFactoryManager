use super::ExplorerNodeOperationArgs;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::explorer::ExplorerOperation;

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

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum ExplorerNodeCommand {
    /// Expand one canonical or native path in every matched explorer.
    Expand(ExplorerNodeOperationArgs),
    /// Collapse one canonical or native path in every matched explorer.
    Collapse(ExplorerNodeOperationArgs),
    /// Toggle one canonical or native path in every matched explorer.
    Toggle(ExplorerNodeOperationArgs),
    /// Refresh one canonical or native path in every matched explorer.
    Refresh(ExplorerNodeOperationArgs),
}

impl ExplorerNodeCommand {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        match self {
            Self::Expand(args) => args.invoke(ExplorerOperation::NodeExpand).await,
            Self::Collapse(args) => args.invoke(ExplorerOperation::NodeCollapse).await,
            Self::Toggle(args) => args.invoke(ExplorerOperation::NodeToggle).await,
            Self::Refresh(args) => args.invoke(ExplorerOperation::NodeRefresh).await,
        }
    }
}
