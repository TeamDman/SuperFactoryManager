use super::GithubReleaseCommand;
use facet::Facet;
use figue as args;
use sfm_core::paths::AppHome;
use std::path::Path;

/// Arguments for GitHub release operations.
#[derive(Facet, Debug)]
pub struct GithubReleaseArgs {
    /// GitHub release subcommand.
    #[facet(args::subcommand)]
    pub command: GithubReleaseCommand,
}

impl GithubReleaseArgs {
    /// # Errors
    ///
    /// Returns an error if the selected GitHub release command fails.
    pub fn invoke(self, app_home: &AppHome, notes_directory: &Path) -> eyre::Result<()> {
        self.command.invoke(app_home, notes_directory)
    }
}
