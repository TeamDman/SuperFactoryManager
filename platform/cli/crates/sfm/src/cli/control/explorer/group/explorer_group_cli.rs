use crate::cli::control::explorer::group::set::ExplorerGroupSetArgs;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ExplorerGroupArgs {
    #[facet(args::subcommand)]
    pub command: ExplorerGroupCommand,
}

impl ExplorerGroupArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        self.command.invoke().await
    }
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum ExplorerGroupCommand {
    Set(ExplorerGroupSetArgs),
}

impl ExplorerGroupCommand {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        match self {
            Self::Set(args) => args.invoke().await,
        }
    }
}
