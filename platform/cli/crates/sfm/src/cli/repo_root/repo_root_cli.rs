use super::RepoRootOpenArgs;
use super::RepoRootSetArgs;
use super::RepoRootShowArgs;
use super::RepoRootUnsetArgs;
use crate::paths::AppHome;
use crate::paths::InvocationDirectory;
use facet::Facet;
use figue as args;
pub(super) use sfm_core::repo_root::REPO_ROOT_FILE;
pub use sfm_core::repo_root::get_repo_root;

/// Arguments for repo root commands.
#[derive(Facet, Debug)]
pub struct RepoRootArgs {
    /// Repo root subcommand.
    #[facet(args::subcommand)]
    pub command: RepoRootCommand,
}

impl RepoRootArgs {
    /// # Errors
    ///
    /// Returns an error if the selected repo root command fails.
    pub fn invoke_in(
        self,
        invocation_dir: &InvocationDirectory<'_>,
        app_home: &AppHome,
    ) -> eyre::Result<()> {
        self.command.invoke_in(invocation_dir, app_home)
    }
}

/// Repo root related commands
#[derive(Facet, Debug)]
#[repr(u8)]
pub enum RepoRootCommand {
    /// Set the repo root path
    Set(RepoRootSetArgs),
    /// Unset the repo root path
    Unset(RepoRootUnsetArgs),
    /// Show the current repo root path
    Show(RepoRootShowArgs),
    /// Open the repo root in the file explorer
    Open(RepoRootOpenArgs),
}

impl RepoRootCommand {
    /// # Errors
    ///
    /// This function will return an error if the operation fails.
    pub fn invoke_in(
        self,
        invocation_dir: &InvocationDirectory<'_>,
        app_home: &AppHome,
    ) -> eyre::Result<()> {
        match self {
            RepoRootCommand::Set(args) => args.invoke_in(invocation_dir, app_home),
            RepoRootCommand::Unset(args) => args.invoke(app_home),
            RepoRootCommand::Show(args) => args.invoke(app_home),
            RepoRootCommand::Open(args) => args.invoke(app_home),
        }
    }
}
