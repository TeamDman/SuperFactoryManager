use crate::cli::instance::list::InstanceListArgs;
use crate::output::CliOutput;
use facet::Facet;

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
