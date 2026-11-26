use crate::cli::spatial::coverage::SpatialCoverageArgs;
use crate::output::CliOutput;
use facet::Facet;

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum SpatialCommand {
    /// Run canvas-owned spatial coverage in a selected live game.
    Coverage(SpatialCoverageArgs),
}

impl SpatialCommand {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        match self {
            Self::Coverage(args) => args.invoke().await,
        }
    }
}
