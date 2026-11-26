use super::ExplorerRootHoistMode;
use crate::cli::TargetArgs;
use crate::cli::explorer::explorer_operation::invoke_explorer_command;
use crate::output::CliOutput;
use crate::protocol::SfmControlExplorerIfNoMatch;
use crate::protocol::SfmControlExplorerOperation;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ExplorerRootHoistSetArgs {
    /// Canonical set-valued explorer selector.
    #[facet(args::positional)]
    pub explorer_selector: String,
    /// Idempotent root presentation mode.
    #[facet(args::positional)]
    pub mode: ExplorerRootHoistMode,
    #[facet(default, flatten)]
    pub target: TargetArgs,
}

impl ExplorerRootHoistSetArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        invoke_explorer_command(
            self.target,
            SfmControlExplorerOperation::RootHoistSet,
            self.explorer_selector,
            String::new(),
            self.mode.canonical().to_owned(),
            SfmControlExplorerIfNoMatch::Fail,
        )
        .await
    }
}
