use super::ExplorerRootHoistMode;
use super::SfmPath;
use crate::protocol::SfmControlExplorerIfNoMatch;
use crate::protocol::SfmControlExplorerOperation;
use crate::protocol::validate_explorer_projection_id;

/// A live explorer query or mutation with its operation-specific operands.
#[derive(Debug)]
pub enum ExplorerOperation {
    List,
    Describe,
    RootList,
    RootAdd {
        path: SfmPath,
        if_no_match: SfmControlExplorerIfNoMatch,
    },
    RootRemove(SfmPath),
    ViewSet(String),
    SortSet(String),
    GroupSet(String),
    RootHoistSet(ExplorerRootHoistMode),
    NodeExpand(SfmPath),
    NodeCollapse(SfmPath),
    NodeToggle(SfmPath),
    NodeRefresh(SfmPath),
}

impl ExplorerOperation {
    pub(super) fn validate(&self) -> eyre::Result<()> {
        match self {
            Self::ViewSet(id) | Self::SortSet(id) | Self::GroupSet(id) => {
                validate_explorer_projection_id(id)
            }
            _ => Ok(()),
        }
    }

    pub(super) const fn if_no_match(&self) -> SfmControlExplorerIfNoMatch {
        match self {
            Self::RootAdd { if_no_match, .. } => *if_no_match,
            _ => SfmControlExplorerIfNoMatch::Fail,
        }
    }

    pub(super) fn canonical_path(&self) -> String {
        match self {
            Self::RootAdd { path, .. }
            | Self::RootRemove(path)
            | Self::NodeExpand(path)
            | Self::NodeCollapse(path)
            | Self::NodeToggle(path)
            | Self::NodeRefresh(path) => path.canonical(),
            _ => String::new(),
        }
    }

    pub(super) fn into_setting_value(self) -> String {
        match self {
            Self::ViewSet(id) | Self::SortSet(id) | Self::GroupSet(id) => id,
            Self::RootHoistSet(mode) => mode.canonical().to_owned(),
            _ => String::new(),
        }
    }

    pub(super) const fn wire_operation(&self) -> SfmControlExplorerOperation {
        match self {
            Self::List => SfmControlExplorerOperation::List,
            Self::Describe => SfmControlExplorerOperation::Describe,
            Self::RootList => SfmControlExplorerOperation::RootList,
            Self::RootAdd { .. } => SfmControlExplorerOperation::RootAdd,
            Self::RootRemove(_) => SfmControlExplorerOperation::RootRemove,
            Self::ViewSet(_) => SfmControlExplorerOperation::ViewSet,
            Self::SortSet(_) => SfmControlExplorerOperation::SortSet,
            Self::GroupSet(_) => SfmControlExplorerOperation::GroupSet,
            Self::RootHoistSet(_) => SfmControlExplorerOperation::RootHoistSet,
            Self::NodeExpand(_) => SfmControlExplorerOperation::NodeExpand,
            Self::NodeCollapse(_) => SfmControlExplorerOperation::NodeCollapse,
            Self::NodeToggle(_) => SfmControlExplorerOperation::NodeToggle,
            Self::NodeRefresh(_) => SfmControlExplorerOperation::NodeRefresh,
        }
    }
}
