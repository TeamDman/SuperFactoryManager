use crate::cli::control::explorer::describe::ExplorerDescribeArgs;
use crate::cli::control::explorer::group::ExplorerGroupArgs;
use crate::cli::control::explorer::list::ExplorerListArgs;
use crate::cli::control::explorer::node::ExplorerNodeArgs;
use crate::cli::control::explorer::root::ExplorerRootArgs;
use crate::cli::control::explorer::sort::ExplorerSortArgs;
use crate::cli::control::explorer::view::ExplorerViewArgs;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue as args;

#[derive(Debug, Facet)]
pub struct ExplorerArgs {
    #[facet(args::subcommand)]
    pub command: ExplorerCommand,
}

impl ExplorerArgs {
    pub(crate) async fn invoke(self) -> eyre::Result<CliOutput> {
        self.command.invoke().await
    }
}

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
            Self::List(args) => Box::pin(args.invoke()).await,
            Self::Describe(args) => Box::pin(args.invoke()).await,
            Self::Root(args) => Box::pin(args.invoke()).await,
            Self::Node(args) => Box::pin(args.invoke()).await,
            Self::View(args) => Box::pin(args.invoke()).await,
            Self::Sort(args) => Box::pin(args.invoke()).await,
            Self::Group(args) => Box::pin(args.invoke()).await,
        }
    }
}
