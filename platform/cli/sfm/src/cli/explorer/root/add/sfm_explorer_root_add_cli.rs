use crate::cli::TargetArgs;
use crate::cli::explorer::explorer_operation::canonicalize_cli_path;
use crate::cli::explorer::explorer_operation::invoke_explorer_command;
use crate::output::CliOutput;
use crate::protocol::SfmControlExplorerIfNoMatch;
use crate::protocol::SfmControlExplorerOperation;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ExplorerRootAddArgs {
    /// Canonical set-valued explorer selector.
    #[facet(args::positional)]
    pub explorer_selector: String,
    /// Canonical SFM path or native filesystem path resolved by this process.
    #[facet(args::positional)]
    pub path: String,
    /// Explicit empty-target behavior. Exact ids cannot use `open-new`.
    #[facet(args::named)]
    pub if_no_match: SfmControlExplorerIfNoMatch,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl ExplorerRootAddArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        invoke_explorer_command(
            self.target,
            SfmControlExplorerOperation::RootAdd,
            self.explorer_selector,
            canonicalize_cli_path(&self.path)?,
            String::new(),
            self.if_no_match,
        )
        .await
    }
}
