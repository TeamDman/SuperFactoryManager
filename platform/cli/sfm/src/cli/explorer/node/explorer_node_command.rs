use super::ExplorerNodeOperationArgs;
use crate::output::CliOutput;
use crate::protocol::SfmControlExplorerOperation;
use facet::Facet;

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
            Self::Expand(args) => args.invoke(SfmControlExplorerOperation::NodeExpand).await,
            Self::Collapse(args) => args.invoke(SfmControlExplorerOperation::NodeCollapse).await,
            Self::Toggle(args) => args.invoke(SfmControlExplorerOperation::NodeToggle).await,
            Self::Refresh(args) => args.invoke(SfmControlExplorerOperation::NodeRefresh).await,
        }
    }
}
