use crate::cli::spatial::coverage::run::SpatialCoverageRunArgs;
use crate::output::CliOutput;
use facet::Facet;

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
