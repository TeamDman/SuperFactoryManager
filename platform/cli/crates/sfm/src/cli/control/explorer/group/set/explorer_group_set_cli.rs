use crate::cli::control::TargetArgs;
use crate::cli::control::explorer::explorer_operation::invoke_explorer_command;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::explorer::ExplorerOperation;

#[derive(Debug, Facet)]
pub struct ExplorerGroupSetArgs {
    /// Canonical set-valued explorer selector.
    #[facet(args::positional)]
    pub explorer_selector: String,
    /// Registry contribution id: `sfm:hierarchy` or `sfm:none`.
    #[facet(args::positional)]
    pub value: String,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl ExplorerGroupSetArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        invoke_explorer_command(
            self.target,
            ExplorerOperation::GroupSet(self.value),
            &self.explorer_selector,
        )
        .await
    }
}
