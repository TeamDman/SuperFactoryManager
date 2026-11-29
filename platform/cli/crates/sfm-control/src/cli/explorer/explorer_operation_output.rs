use crate::protocol::SfmControlExplorerIfNoMatch;
use crate::protocol::SfmControlExplorerOperation;
use crate::protocol::SfmControlExplorerOperationResult;
use crate::protocol::SfmControlExplorerOperationStatus;
use crate::protocol::SfmControlExplorerTargetResult;
use facet::Facet;

#[derive(Debug, Facet)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each independent field is part of the wire or output schema."
)]
pub(super) struct ExplorerOperationOutput {
    schema: String,
    instance_id: String,
    process_id: u32,
    request_id: String,
    operation: SfmControlExplorerOperation,
    explorer_selector: String,
    canonical_path: String,
    setting_value: String,
    if_no_match: SfmControlExplorerIfNoMatch,
    pub(super) status: SfmControlExplorerOperationStatus,
    captured_target_count: u32,
    matched_target_count: u32,
    changed_target_count: u32,
    opened_target_count: u32,
    selection_revision_present: bool,
    selection_revision: i64,
    child_relation_revision_present: bool,
    child_relation_revision: i64,
    targets: Vec<SfmControlExplorerTargetResult>,
    pub(super) feedback: Vec<String>,
    resulting_screen_present: bool,
    resulting_screen: String,
    workspace_present: bool,
    workspace_panel_count: u32,
}

impl From<SfmControlExplorerOperationResult> for ExplorerOperationOutput {
    fn from(result: SfmControlExplorerOperationResult) -> Self {
        Self {
            schema: explorer_output_schema(result.operation).to_owned(),
            instance_id: result.instance_id,
            process_id: result.process_id,
            request_id: result.request_id,
            operation: result.operation,
            explorer_selector: result.explorer_selector,
            canonical_path: result.canonical_path,
            setting_value: result.setting_value,
            if_no_match: result.if_no_match,
            status: result.status,
            captured_target_count: result.captured_target_count,
            matched_target_count: result.matched_target_count,
            changed_target_count: result.changed_target_count,
            opened_target_count: result.opened_target_count,
            selection_revision_present: result.selection_revision_present,
            selection_revision: result.selection_revision,
            child_relation_revision_present: result.child_relation_revision_present,
            child_relation_revision: result.child_relation_revision,
            targets: result.targets,
            feedback: result.feedback,
            resulting_screen_present: result.resulting_screen_present,
            resulting_screen: result.resulting_screen,
            workspace_present: result.workspace_present,
            workspace_panel_count: result.workspace_panel_count,
        }
    }
}

const fn explorer_output_schema(operation: SfmControlExplorerOperation) -> &'static str {
    match operation {
        SfmControlExplorerOperation::List => "sfm.explorer-list/1",
        SfmControlExplorerOperation::Describe => "sfm.explorer-describe/1",
        SfmControlExplorerOperation::RootList => "sfm.explorer-root-list/1",
        SfmControlExplorerOperation::RootAdd => "sfm.explorer-root-add/1",
        SfmControlExplorerOperation::RootRemove => "sfm.explorer-root-remove/1",
        SfmControlExplorerOperation::ViewSet => "sfm.explorer-view-set/1",
        SfmControlExplorerOperation::SortSet => "sfm.explorer-sort-set/1",
        SfmControlExplorerOperation::GroupSet => "sfm.explorer-group-set/1",
        SfmControlExplorerOperation::RootHoistSet => "sfm.explorer-root-hoist-set/1",
        SfmControlExplorerOperation::NodeExpand => "sfm.explorer-node-expand/1",
        SfmControlExplorerOperation::NodeCollapse => "sfm.explorer-node-collapse/1",
        SfmControlExplorerOperation::NodeToggle => "sfm.explorer-node-toggle/1",
        SfmControlExplorerOperation::NodeRefresh => "sfm.explorer-node-refresh/1",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_explorer_operation_has_a_versioned_output_schema() {
        let schemas = [
            SfmControlExplorerOperation::List,
            SfmControlExplorerOperation::Describe,
            SfmControlExplorerOperation::RootList,
            SfmControlExplorerOperation::RootAdd,
            SfmControlExplorerOperation::RootRemove,
            SfmControlExplorerOperation::ViewSet,
            SfmControlExplorerOperation::SortSet,
            SfmControlExplorerOperation::GroupSet,
            SfmControlExplorerOperation::RootHoistSet,
            SfmControlExplorerOperation::NodeExpand,
            SfmControlExplorerOperation::NodeCollapse,
            SfmControlExplorerOperation::NodeToggle,
            SfmControlExplorerOperation::NodeRefresh,
        ]
        .map(explorer_output_schema);
        assert!(schemas.iter().all(|schema| schema.ends_with("/1")));
        let unique = schemas.into_iter().collect::<BTreeSet<_>>();
        assert_eq!(unique.len(), 13);
    }
}
