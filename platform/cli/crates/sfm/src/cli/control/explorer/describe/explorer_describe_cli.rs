use crate::cli::control::TargetArgs;
use crate::cli::control::explorer::explorer_operation::invoke_explorer_command;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::explorer::ExplorerOperation;

#[derive(Debug, Facet)]
pub struct ExplorerDescribeArgs {
    /// Canonical set-valued explorer selector, for example `id(explorer-1)`.
    #[facet(args::positional)]
    pub explorer_selector: String,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl ExplorerDescribeArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        invoke_explorer_command(
            self.target,
            ExplorerOperation::Describe,
            &self.explorer_selector,
        )
        .await
    }
}
