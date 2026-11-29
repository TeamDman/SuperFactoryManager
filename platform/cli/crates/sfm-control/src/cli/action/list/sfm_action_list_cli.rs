use crate::cli::TargetArgs;
use crate::cli::structured_action::invoke_structured_action;
use crate::output::CliOutput;
use facet::Facet;
use figue as args;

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
        let mode = self.mode.unwrap_or_else(|| "available".to_owned());
        eyre::ensure!(
            matches!(mode.as_str(), "available" | "all"),
            "action list mode must be available or all"
        );
        invoke_structured_action(
            self.target,
            vec!["sfm:action/list".to_owned(), mode],
            "sfm.action-list/1",
            "action list",
        )
        .await
    }
}
