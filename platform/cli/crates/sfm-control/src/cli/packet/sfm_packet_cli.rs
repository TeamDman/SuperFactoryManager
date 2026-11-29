use super::PacketCommand;
use crate::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct PacketArgs {
    #[facet(args::subcommand)]
    pub command: PacketCommand,
}

impl PacketArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        self.command.invoke().await
    }
}
