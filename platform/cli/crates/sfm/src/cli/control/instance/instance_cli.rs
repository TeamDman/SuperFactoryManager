use crate::cli::control::instance::list::InstanceListArgs;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct InstanceArgs {
    #[facet(args::subcommand)]
    pub command: InstanceCommand,
}

impl InstanceArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        self.command.invoke().await
    }
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum InstanceCommand {
    /// List and live-probe published game instances.
    List(InstanceListArgs),
}

impl InstanceCommand {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        match self {
            Self::List(args) => args.invoke().await,
        }
    }
}
