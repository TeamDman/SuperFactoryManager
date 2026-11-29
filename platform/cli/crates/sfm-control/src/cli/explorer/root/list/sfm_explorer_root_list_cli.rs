use crate::cli::TargetArgs;
use crate::cli::explorer::explorer_operation::invoke_explorer_command;
use crate::output::CliOutput;
use crate::protocol::SfmControlExplorerIfNoMatch;
use crate::protocol::SfmControlExplorerOperation;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ExplorerRootListArgs {
    /// Canonical set-valued explorer selector.
    #[facet(args::positional)]
    pub explorer_selector: String,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl ExplorerRootListArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        invoke_explorer_command(
            self.target,
            SfmControlExplorerOperation::RootList,
            self.explorer_selector,
            String::new(),
            String::new(),
            SfmControlExplorerIfNoMatch::Fail,
        )
        .await
    }
}
