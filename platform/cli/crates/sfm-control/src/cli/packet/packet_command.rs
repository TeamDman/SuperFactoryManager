use crate::cli::packet::list::PacketListArgs;
use crate::cli::packet::send::PacketSendArgs;
use crate::output::CliOutput;
use facet::Facet;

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
