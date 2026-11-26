use crate::cli::action::help::ActionHelpArgs;
use crate::cli::action::list::ActionListArgs;
use crate::cli::invoke::InvokeArgs;
use crate::output::CliOutput;
use facet::Facet;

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
