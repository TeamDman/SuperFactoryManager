use crate::InstanceTarget;
use crate::StructuredJsonReport;
use crate::structured_action::invoke_structured_action;

/// Read the registered definition of an exact client action.
#[derive(Debug)]
pub struct ActionHelpRequest {
    pub action_id: String,
    pub target: InstanceTarget,
}

impl ActionHelpRequest {
    /// Execute against the selected live game.
    ///
    /// # Errors
    ///
    /// Returns an error if validation, discovery, or the action fails.
    pub async fn execute(self) -> eyre::Result<StructuredJsonReport> {
        invoke_structured_action(
            &self.target,
            vec!["sfm:help".to_owned(), self.action_id],
            "sfm.action-help/1",
            "action help",
        )
        .await
        .map(StructuredJsonReport::from)
    }
}
