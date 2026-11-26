use crate::cli::TargetArgs;
use crate::cli::instance::descriptor_directory::descriptor_directory;
use crate::cli::invoke::invoke_output::InvokeOutput;
use crate::client::invoke_client_action;
use crate::discovery::discover_instances_in;
use crate::discovery::select_instance;
use crate::output::CliOutput;
use crate::protocol::validate_action_tokens;
use facet::Facet;
use figue as args;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct InvokeArgs {
    /// Read descriptors from this directory. Defaults to the local SFM instance directory.
    #[facet(default, args::named)]
    pub descriptor_dir: Option<PathBuf>,
    /// Registered SFM client action id followed by its action arguments.
    #[facet(args::positional)]
    pub action: Vec<String>,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl InvokeArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        validate_action_tokens(&self.action)?;
        let snapshot = discover_instances_in(&descriptor_directory(self.descriptor_dir)?).await?;
        let selected = select_instance(
            &snapshot,
            self.target.instance_pid,
            self.target.instance_id.as_deref(),
        )?;
        let result = invoke_client_action(&selected, self.action).await?;
        Ok(CliOutput::facet(InvokeOutput {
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
        }))
    }
}
