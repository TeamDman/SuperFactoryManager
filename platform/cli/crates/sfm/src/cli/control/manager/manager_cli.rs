use crate::cli::control::manager::show::ManagerShowArgs;
use crate::cli::output::CliOutput;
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

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum ManagerCommand {
    /// Read the program and labels of one loaded manager in the exact dimension and position.
    Show(ManagerShowArgs),
}
