use crate::cli::explorer::group::set::ExplorerGroupSetArgs;
use crate::output::CliOutput;
use facet::Facet;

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
