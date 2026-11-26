use crate::cli::explorer::describe::ExplorerDescribeArgs;
use crate::cli::explorer::group::ExplorerGroupArgs;
use crate::cli::explorer::list::ExplorerListArgs;
use crate::cli::explorer::node::ExplorerNodeArgs;
use crate::cli::explorer::root::ExplorerRootArgs;
use crate::cli::explorer::sort::ExplorerSortArgs;
use crate::cli::explorer::view::ExplorerViewArgs;
use crate::output::CliOutput;
use facet::Facet;

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum ExplorerCommand {
    /// List explorer sessions matched by an explicit set-valued selector.
    List(ExplorerListArgs),
    /// Describe explorer state and revision evidence for matched sessions.
    Describe(ExplorerDescribeArgs),
    /// Query or mutate explorer roots.
    Root(ExplorerRootArgs),
    /// Change expansion state or refresh one path in matched explorers.
    Node(ExplorerNodeArgs),
    /// Change explorer view projection.
    View(ExplorerViewArgs),
    /// Change explorer sort projection.
    Sort(ExplorerSortArgs),
    /// Change explorer grouping projection.
    Group(ExplorerGroupArgs),
}

impl ExplorerCommand {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        match self {
            Self::List(args) => args.invoke().await,
            Self::Describe(args) => args.invoke().await,
            Self::Root(args) => args.invoke().await,
            Self::Node(args) => args.invoke().await,
            Self::View(args) => args.invoke().await,
            Self::Sort(args) => args.invoke().await,
            Self::Group(args) => args.invoke().await,
        }
    }
}
