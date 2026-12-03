use crate::cli::control::explorer::view::set::ExplorerViewSetArgs;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ExplorerViewArgs {
    #[facet(args::subcommand)]
    pub command: ExplorerViewCommand,
}

impl ExplorerViewArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        self.command.invoke().await
    }
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum ExplorerViewCommand {
    Set(ExplorerViewSetArgs),
}

impl ExplorerViewCommand {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        match self {
            Self::Set(args) => args.invoke().await,
        }
    }
}
