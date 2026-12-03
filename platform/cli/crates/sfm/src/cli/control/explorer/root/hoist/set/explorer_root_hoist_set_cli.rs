use crate::cli::control::TargetArgs;
use crate::cli::control::explorer::explorer_operation::invoke_explorer_command;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;
use sfm_control::explorer::ExplorerOperation;
use sfm_control::explorer::ExplorerRootHoistMode;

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
            ExplorerOperation::RootHoistSet(self.mode),
            &self.explorer_selector,
        )
        .await
    }
}
