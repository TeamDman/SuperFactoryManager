use crate::cli::control::TargetArgs;
use crate::cli::control::explorer::explorer_operation::invoke_explorer_command;
use crate::cli::control::explorer::explorer_operation::parse_cli_path;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::explorer::ExplorerOperation;

#[derive(Debug, Facet)]
pub struct ExplorerRootRemoveArgs {
    /// Canonical set-valued explorer selector.
    #[facet(args::positional)]
    pub explorer_selector: String,
    /// Canonical SFM path or native filesystem path resolved by this process.
    #[facet(args::positional)]
    pub path: String,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl ExplorerRootRemoveArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        invoke_explorer_command(
            self.target,
            ExplorerOperation::RootRemove(parse_cli_path(&self.path)?),
            &self.explorer_selector,
        )
        .await
    }
}
