use crate::cli::control::TargetArgs;
use crate::cli::control::explorer::explorer_operation::invoke_explorer_command;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::explorer::ExplorerOperation;

#[derive(Debug, Facet)]
pub struct ExplorerSortSetArgs {
    /// Canonical set-valued explorer selector.
    #[facet(args::positional)]
    pub explorer_selector: String,
    /// Registry contribution id: `sfm:name`, `sfm:extension`, or `sfm:icon`.
    #[facet(args::positional)]
    pub value: String,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl ExplorerSortSetArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        invoke_explorer_command(
            self.target,
            ExplorerOperation::SortSet(self.value),
            &self.explorer_selector,
        )
        .await
    }
}
