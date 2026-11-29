use crate::cli::TargetArgs;
use crate::cli::explorer::explorer_operation::invoke_explorer_projection_setting;
use crate::output::CliOutput;
use crate::protocol::SfmControlExplorerOperation;
use facet::Facet;
use figue as args;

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
        invoke_explorer_projection_setting(
            self.target,
            SfmControlExplorerOperation::GroupSet,
            self.explorer_selector,
            self.value,
        )
        .await
    }
}
