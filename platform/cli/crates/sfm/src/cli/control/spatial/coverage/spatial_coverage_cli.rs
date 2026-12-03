use crate::cli::control::spatial::coverage::run::SpatialCoverageRunArgs;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct SpatialCoverageArgs {
    #[facet(args::subcommand)]
    pub command: SpatialCoverageCommand,
}

impl SpatialCoverageArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        self.command.invoke().await
    }
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum SpatialCoverageCommand {
    /// Produce document or workspace spatial-coverage evidence and artifacts.
    Run(SpatialCoverageRunArgs),
}

impl SpatialCoverageCommand {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        match self {
            Self::Run(args) => args.invoke().await,
        }
    }
}
