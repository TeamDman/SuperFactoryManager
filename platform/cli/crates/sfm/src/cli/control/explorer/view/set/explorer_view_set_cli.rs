use crate::cli::control::TargetArgs;
use crate::cli::control::explorer::explorer_operation::invoke_explorer_command;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::explorer::ExplorerOperation;

#[derive(Debug, Facet)]
pub struct ExplorerViewSetArgs {
    /// Canonical set-valued explorer selector.
    #[facet(args::positional)]
    pub explorer_selector: String,
    /// Registry contribution id: `sfm:list` or `sfm:small_icons`.
    #[facet(args::positional)]
    pub value: String,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl ExplorerViewSetArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        invoke_explorer_command(
            self.target,
            ExplorerOperation::ViewSet(self.value),
            &self.explorer_selector,
        )
        .await
    }
}
