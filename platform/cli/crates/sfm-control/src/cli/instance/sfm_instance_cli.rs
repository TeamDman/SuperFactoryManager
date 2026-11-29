use super::InstanceCommand;
use crate::output::CliOutput;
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
