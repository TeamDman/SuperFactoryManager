use super::ActionListMode;
use crate::InstanceTarget;
use crate::StructuredJsonReport;
use crate::structured_action::invoke_structured_action;

/// List the registered actions for a selected live game.
#[derive(Debug)]
pub struct ActionListRequest {
    pub mode: ActionListMode,
    pub target: InstanceTarget,
}

impl ActionListRequest {
    /// Execute against the selected live game.
    ///
    /// # Errors
    ///
    /// Returns an error if validation, discovery, or the action fails.
    pub async fn execute(self) -> eyre::Result<StructuredJsonReport> {
        invoke_structured_action(
            &self.target,
            vec!["sfm:action/list".to_owned(), self.mode.token().to_owned()],
            "sfm.action-list/1",
            "action list",
        )
        .await
        .map(StructuredJsonReport::from)
    }
}
