use crate::cli::control::action::help::ActionHelpArgs;
use crate::cli::control::action::list::ActionListArgs;
use crate::cli::control::invoke::InvokeArgs;
use crate::cli::output::CliOutput;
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

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum ActionCommand {
    /// Invoke one registered action using the canonical spelling.
    Invoke(InvokeArgs),
    /// List registered actions and their presentation metadata.
    List(ActionListArgs),
    /// Open or return help for one action.
    Help(ActionHelpArgs),
}

impl ActionCommand {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        match self {
            Self::Invoke(args) => args.invoke().await,
            Self::List(args) => args.invoke().await,
            Self::Help(args) => args.invoke().await,
        }
    }
}
