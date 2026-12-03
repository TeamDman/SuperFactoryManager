use crate::cli::control::TargetArgs;
use crate::cli::control::structured_action::structured_output;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::action::ActionListRequest;

#[derive(Debug, Facet)]
pub struct ActionListArgs {
    /// Either `available` (the default) or `all`.
    #[facet(default, args::positional)]
    pub mode: Option<String>,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl ActionListArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        let report = ActionListRequest {
            mode: self
                .mode
                .as_deref()
                .map(str::parse)
                .transpose()?
                .unwrap_or_default(),
            target: self.target.into(),
        }
        .execute()
        .await?;
        structured_output(report, "action list")
    }
}
