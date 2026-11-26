use super::SpatialCommand;
use crate::output::CliOutput;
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
