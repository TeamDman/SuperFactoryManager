use crate::cli::control::TargetArgs;
use crate::cli::control::explorer::explorer_operation::invoke_explorer_command;
use crate::cli::control::explorer::explorer_operation::parse_cli_path;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::explorer::ExplorerOperation;
use sfm_control::protocol::SfmControlExplorerIfNoMatch;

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
            ExplorerOperation::RootAdd {
                path: parse_cli_path(&self.path)?,
                if_no_match: self.if_no_match,
            },
            &self.explorer_selector,
        )
        .await
    }
}
