use crate::cli::control::spatial::coverage::SpatialCoverageArgs;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct SpatialArgs {
    #[facet(args::subcommand)]
    pub command: SpatialCommand,
}

impl SpatialArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        self.command.invoke().await
    }
}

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
