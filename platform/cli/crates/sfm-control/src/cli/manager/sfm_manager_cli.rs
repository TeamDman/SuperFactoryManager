use super::ManagerCommand;
use crate::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ManagerArgs {
    #[facet(args::subcommand)]
    pub command: ManagerCommand,
}

impl ManagerArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        match self.command {
            ManagerCommand::Show(args) => args.invoke().await,
        }
    }
}
