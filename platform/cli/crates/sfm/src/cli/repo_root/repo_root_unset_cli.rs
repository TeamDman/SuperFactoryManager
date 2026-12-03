use eyre::Context;
use facet::Facet;
use sfm_core::paths::AppHome;
use sfm_core::terminal_output::stdout_line;
use std::fs::remove_file;
use tracing::info;

/// Arguments for unsetting the configured repo root.
#[derive(Facet, Debug)]
pub struct RepoRootUnsetArgs;

impl RepoRootUnsetArgs {
    /// # Errors
    ///
    /// Returns an error if the repo root file exists but cannot be removed.
    pub fn invoke(self, app_home: &AppHome) -> eyre::Result<()> {
        let repo_root_file = app_home.file_path(super::repo_root_cli::REPO_ROOT_FILE);

        if repo_root_file.exists() {
            remove_file(&repo_root_file).wrap_err("Failed to remove repo root file")?;
            info!("Repo root unset");
            stdout_line("Default repo root unset")
        } else {
            info!("Repo root was not set");
            stdout_line("Default repo root was not set")
        }
    }
}
