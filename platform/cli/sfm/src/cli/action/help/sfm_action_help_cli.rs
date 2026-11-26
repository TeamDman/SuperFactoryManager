use crate::cli::TargetArgs;
use crate::cli::structured_action::invoke_structured_action;
use crate::output::CliOutput;
use crate::protocol::validate_action_tokens;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ActionHelpArgs {
    #[facet(args::positional)]
    pub action_id: String,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl ActionHelpArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        validate_action_tokens(&["sfm:help".to_owned(), self.action_id.clone()])?;
        invoke_structured_action(
            self.target,
            vec!["sfm:help".to_owned(), self.action_id],
            "sfm.action-help/1",
            "action help",
        )
        .await
    }
}
