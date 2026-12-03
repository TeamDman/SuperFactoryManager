use super::LogLevel;
use super::LogTail;
use crate::InstanceTarget;
use crate::StructuredJsonReport;
use crate::structured_action::invoke_structured_action;

/// Read a bounded tail of SFM log records from the selected game.
#[derive(Debug)]
pub struct LogsRequest {
    pub tail: LogTail,
    pub level: LogLevel,
    pub target: InstanceTarget,
}

impl LogsRequest {
    /// Execute against the selected live game.
    ///
    /// # Errors
    ///
    /// Returns an error if validation, discovery, or the action fails.
    pub async fn execute(self) -> eyre::Result<StructuredJsonReport> {
        invoke_structured_action(
            &self.target,
            vec![
                "sfm:logs".to_owned(),
                self.tail.count().to_string(),
                self.level.token().to_owned(),
            ],
            "sfm.logs/1",
            "logs",
        )
        .await
        .map(StructuredJsonReport::from)
    }
}
