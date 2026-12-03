use crate::cli::control::TargetArgs;
use crate::cli::control::explorer::explorer_operation::invoke_explorer_command;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::explorer::ExplorerOperation;

#[derive(Debug, Facet)]
pub struct ExplorerListArgs {
    /// Canonical set-valued explorer selector, for example `all` or `focused`.
    #[facet(args::positional)]
    pub explorer_selector: String,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl ExplorerListArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        invoke_explorer_command(
            self.target,
            ExplorerOperation::List,
            &self.explorer_selector,
        )
        .await
    }
}
