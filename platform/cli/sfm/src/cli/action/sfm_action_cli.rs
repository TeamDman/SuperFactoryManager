use super::ActionCommand;
use crate::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ActionArgs {
    #[facet(args::subcommand)]
    pub command: ActionCommand,
}

impl ActionArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        self.command.invoke().await
    }
}
