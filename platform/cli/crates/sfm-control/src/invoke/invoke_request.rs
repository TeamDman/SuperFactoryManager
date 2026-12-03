use super::InvokeOutput;
use crate::InstanceTarget;
use crate::client::invoke_client_action;
use crate::discovery::discover_instances_in;
use crate::instance::descriptor_directory;
use crate::protocol::validate_action_tokens;
use std::path::PathBuf;

/// Invoke one registered client action on a selected live game.
#[derive(Debug)]
pub struct InvokeRequest {
    /// Read descriptors from this directory. Defaults to the local SFM instance directory.
    pub descriptor_dir: Option<PathBuf>,
    /// Registered SFM client action id followed by its action arguments.
    pub action: Vec<String>,
    pub target: InstanceTarget,
}

impl InvokeRequest {
    /// Execute the request against the selected control instance.
    ///
    /// # Errors
    ///
    /// Returns an error if validation, discovery, or the operation fails.
    pub async fn execute(self) -> eyre::Result<InvokeOutput> {
        validate_action_tokens(&self.action)?;
        let snapshot = discover_instances_in(&descriptor_directory(self.descriptor_dir)?).await?;
        let selected = self.target.select(&snapshot)?;
        let result = invoke_client_action(&selected, self.action).await?;
        Ok(InvokeOutput {
            schema: "sfm.invoke/1".to_owned(),
            instance_id: result.instance_id,
            process_id: result.process_id,
            request_id: result.request_id,
            canonical_action: result.canonical_action,
            result_code: result.result_code,
            feedback: result.feedback,
            structured_result_present: result.structured_result_present,
            structured_result_schema: result.structured_result_schema,
            structured_result_json: result.structured_result_json,
            resulting_screen_present: result.resulting_screen_present,
            resulting_screen: result.resulting_screen,
            workspace_present: result.workspace_present,
            workspace_panel_count: result.workspace_panel_count,
        })
    }
}
