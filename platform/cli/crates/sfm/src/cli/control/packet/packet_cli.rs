use crate::cli::control::packet::list::PacketListArgs;
use crate::cli::control::packet::send::PacketSendArgs;
use crate::cli::output::CliOutput;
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

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum PacketCommand {
    /// Read one bounded page from the current packet observation session.
    List(PacketListArgs),
    /// Attempt one exact-address packet insertion through the local client.
    Send(PacketSendArgs),
}

impl PacketCommand {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        match self {
            Self::List(args) => args.invoke().await,
            Self::Send(args) => args.invoke().await,
        }
    }
}
