use crate::cli::action::ActionArgs;
use crate::cli::explorer::ExplorerArgs;
use crate::cli::instance::InstanceArgs;
use crate::cli::invoke::InvokeArgs;
use crate::cli::logs::LogsArgs;
use crate::cli::manager::ManagerArgs;
use crate::cli::packet::PacketArgs;
use crate::cli::spatial::SpatialArgs;
use crate::cli::terminal::TerminalArgs;
use crate::output::CliOutput;
use facet::Facet;

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum Command {
    /// Discover and inspect live SFM Minecraft instances.
    Instance(InstanceArgs),
    /// Query and mutate generic explorer sessions in a selected game.
    Explorer(ExplorerArgs),
    /// Observe and send bounded packet values in a private integrated world.
    Packet(PacketArgs),
    /// Run spatial analysis and coverage operations in a selected game.
    Spatial(SpatialArgs),
    /// Invoke one registered SFM client action in a selected game.
    Invoke(InvokeArgs),
    /// Use the canonical action command family.
    Action(ActionArgs),
    /// Read recent Java SFM log records from a selected game.
    Logs(LogsArgs),
    /// Read an exact manager through the operator-authorized server query.
    Manager(ManagerArgs),
    /// Run a bounded structured terminal worker without opening a window.
    Terminal(TerminalArgs),
}

impl Command {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        match self {
            Self::Instance(args) => args.invoke().await,
            Self::Explorer(args) => args.invoke().await,
            Self::Packet(args) => args.invoke().await,
            Self::Spatial(args) => args.invoke().await,
            Self::Invoke(args) => args.invoke().await,
            Self::Action(args) => args.invoke().await,
            Self::Logs(args) => args.invoke().await,
            Self::Manager(args) => args.invoke().await,
            Self::Terminal(args) => args.invoke(),
        }
    }
}
