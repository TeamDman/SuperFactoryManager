use crate::cli::control::TargetArgs;
use crate::cli::control::structured_action::structured_output;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::action::ActionHelpRequest;

#[derive(Debug, Facet)]
pub struct ActionHelpArgs {
    #[facet(args::positional)]
    pub action_id: String,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl ActionHelpArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let report = ActionHelpRequest {
            action_id: self.action_id,
            target: self.target.into(),
        }
        .execute()
        .await?;
        structured_output(report, "action help")
    }
}
