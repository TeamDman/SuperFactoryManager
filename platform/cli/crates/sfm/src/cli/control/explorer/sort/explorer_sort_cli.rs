use crate::cli::control::explorer::sort::set::ExplorerSortSetArgs;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ExplorerSortArgs {
    #[facet(args::subcommand)]
    pub command: ExplorerSortCommand,
}

impl ExplorerSortArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        self.command.invoke().await
    }
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum ExplorerSortCommand {
    Set(ExplorerSortSetArgs),
}

impl ExplorerSortCommand {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        match self {
            Self::Set(args) => args.invoke().await,
        }
    }
}
