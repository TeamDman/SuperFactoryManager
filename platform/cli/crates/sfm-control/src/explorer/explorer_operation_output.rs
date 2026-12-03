use crate::protocol::SfmControlExplorerIfNoMatch;
use crate::protocol::SfmControlExplorerOperation;
use crate::protocol::SfmControlExplorerOperationResult;
use crate::protocol::SfmControlExplorerOperationStatus;
use crate::protocol::SfmControlExplorerTargetResult;
use facet::Facet;

/// The versioned result of a live explorer query or mutation.
#[derive(Debug, Facet)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each independent field is part of the wire or output schema."
)]
pub struct ExplorerOperationOutput {
    pub schema: String,
    pub instance_id: String,
    pub process_id: u32,
    pub request_id: String,
    pub operation: SfmControlExplorerOperation,
    pub explorer_selector: String,
    pub canonical_path: String,
    pub setting_value: String,
    pub if_no_match: SfmControlExplorerIfNoMatch,
    pub status: SfmControlExplorerOperationStatus,
    pub captured_target_count: u32,
    pub matched_target_count: u32,
    pub changed_target_count: u32,
    pub opened_target_count: u32,
    pub selection_revision_present: bool,
    pub selection_revision: i64,
    pub child_relation_revision_present: bool,
    pub child_relation_revision: i64,
    pub targets: Vec<SfmControlExplorerTargetResult>,
    pub feedback: Vec<String>,
    pub resulting_screen_present: bool,
    pub resulting_screen: String,
    pub workspace_present: bool,
    pub workspace_panel_count: u32,
}

impl ExplorerOperationOutput {
    /// Return the stable status code for this operation and outcome.
    #[must_use]
    pub const fn exit_code(&self) -> u8 {
        explorer_exit_code(self.operation, self.status)
    }
}

const fn explorer_exit_code(
    operation: SfmControlExplorerOperation,
    status: SfmControlExplorerOperationStatus,
) -> u8 {
    if matches!(operation, SfmControlExplorerOperation::List)
        && matches!(status, SfmControlExplorerOperationStatus::NoMatch)
    {
        // An empty filtered listing is a successful query. Describe and every
        // mutating command retain the typed no-match exit status.
        0
    } else {
        status.cli_exit_code()
    }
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
    fn explorer_result(
        status: SfmControlExplorerOperationStatus,
    ) -> SfmControlExplorerOperationResult {
        SfmControlExplorerOperationResult {
            instance_id: "game-1".to_owned(),
            process_id: 42,
            request_id: "request-1".to_owned(),
            operation: SfmControlExplorerOperation::NodeRefresh,
            explorer_selector: "id(explorer-1)".to_owned(),
            canonical_path: "registry://minecraft/item/".to_owned(),
            setting_value: String::new(),
            if_no_match: SfmControlExplorerIfNoMatch::Fail,
            status,
            captured_target_count: 0,
            matched_target_count: 0,
            changed_target_count: 0,
            opened_target_count: 0,
            selection_revision_present: false,
            selection_revision: 0,
            child_relation_revision_present: false,
            child_relation_revision: 0,
            targets: Vec::new(),
            feedback: vec!["typed explorer outcome".to_owned()],
            resulting_screen_present: false,
            resulting_screen: String::new(),
            workspace_present: false,
            workspace_panel_count: 0,
        }
    }

    #[test]
    fn typed_explorer_failures_remain_structured_and_set_nonzero_status() {
        for (status, expected_exit_code) in [
            (SfmControlExplorerOperationStatus::NoMatch, 2),
            (SfmControlExplorerOperationStatus::Rejected, 1),
        ] {
            let mut result = explorer_result(status);
            if status == SfmControlExplorerOperationStatus::NoMatch {
                result.operation = SfmControlExplorerOperation::Describe;
            }
            let structured = ExplorerOperationOutput::from(result.clone());
            assert_eq!(structured.status, status);
            assert_eq!(structured.feedback, ["typed explorer outcome"]);
            assert_eq!(
                ExplorerOperationOutput::from(result).exit_code(),
                expected_exit_code
            );
        }
        assert_eq!(
            ExplorerOperationOutput::from(explorer_result(
                SfmControlExplorerOperationStatus::Applied
            ))
            .exit_code(),
            0
        );

        let mut empty_list = explorer_result(SfmControlExplorerOperationStatus::NoMatch);
        empty_list.operation = SfmControlExplorerOperation::List;
        assert_eq!(ExplorerOperationOutput::from(empty_list).exit_code(), 0);
    }
}
