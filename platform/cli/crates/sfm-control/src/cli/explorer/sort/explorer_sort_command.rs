use crate::cli::explorer::sort::set::ExplorerSortSetArgs;
use crate::output::CliOutput;
use facet::Facet;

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
