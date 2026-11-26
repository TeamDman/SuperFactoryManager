use crate::cli::explorer::view::set::ExplorerViewSetArgs;
use crate::output::CliOutput;
use facet::Facet;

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
