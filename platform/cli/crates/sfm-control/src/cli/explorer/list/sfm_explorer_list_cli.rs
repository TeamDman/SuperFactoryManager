use crate::cli::TargetArgs;
use crate::cli::explorer::explorer_operation::invoke_explorer_command;
use crate::output::CliOutput;
use crate::protocol::SfmControlExplorerIfNoMatch;
use crate::protocol::SfmControlExplorerOperation;
use facet::Facet;
use figue as args;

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
            SfmControlExplorerOperation::List,
            self.explorer_selector,
            String::new(),
            String::new(),
            SfmControlExplorerIfNoMatch::Fail,
        )
        .await
    }
}
