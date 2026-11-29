use super::SpatialCoverageCommand;
use crate::output::CliOutput;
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
