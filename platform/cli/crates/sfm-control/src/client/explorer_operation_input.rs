use crate::protocol::SfmControlExplorerIfNoMatch;
use crate::protocol::SfmControlExplorerOperation;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ExplorerOperationInput {
    pub operation: SfmControlExplorerOperation,
    pub explorer_selector: String,
    pub canonical_path: String,
    pub setting_value: String,
    pub if_no_match: SfmControlExplorerIfNoMatch,
}
