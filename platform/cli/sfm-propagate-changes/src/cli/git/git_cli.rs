use crate::paths::AppHome;
use facet::Facet;
use figue::{self as args};

/// Arguments for git operations across all worktrees.
#[derive(Facet, Debug)]
pub struct GitArgs {
    /// Git subcommand.
    #[facet(args::subcommand)]
    pub command: GitCommand,
}

impl GitArgs {
    /// # Errors
    ///
    /// Returns an error if the selected git command fails.
    pub fn invoke(self, app_home: &AppHome) -> eyre::Result<()> {
        self.command.invoke(app_home)
    }
}

/// Git operation commands across all worktrees
#[derive(Facet, Debug)]
#[repr(u8)]
pub enum GitCommand {
    /// Show git status for all worktrees
    Status(super::status::GitStatusArgs),
}

impl GitCommand {
    /// # Errors
    ///
    /// This function will return an error if the subcommand fails.
    pub fn invoke(self, app_home: &AppHome) -> eyre::Result<()> {
        match self {
            GitCommand::Status(args) => args.invoke(app_home),
        }
    }
}
