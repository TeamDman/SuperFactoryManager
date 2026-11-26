use crate::cli::TargetArgs;
use crate::cli::explorer::explorer_operation::canonicalize_cli_path;
use crate::cli::explorer::explorer_operation::invoke_explorer_command;
use crate::output::CliOutput;
use crate::protocol::SfmControlExplorerIfNoMatch;
use crate::protocol::SfmControlExplorerOperation;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ExplorerNodeOperationArgs {
    /// Canonical set-valued explorer selector.
    #[facet(args::positional)]
    pub explorer_selector: String,
    /// Canonical SFM path or native filesystem path resolved by this process.
    #[facet(args::positional)]
    pub path: String,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl ExplorerNodeOperationArgs {
    pub(crate) async fn invoke(
        self,
        operation: SfmControlExplorerOperation,
    ) -> eyre::Result<CliOutput> {
        invoke_explorer_command(
            self.target,
            operation,
            self.explorer_selector,
            canonicalize_cli_path(&self.path)?,
            String::new(),
            SfmControlExplorerIfNoMatch::Fail,
        )
        .await
    }
}
