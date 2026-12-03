use facet::Facet;
use sfm_core::paths::AppHome;
use sfm_core::repo_root::get_repo_root;
use sfm_core::terminal_output::stdout_line;

/// Arguments for showing the configured repo root.
#[derive(Facet, Debug)]
pub struct RepoRootShowArgs;

impl RepoRootShowArgs {
    /// # Errors
    ///
    /// Returns an error if the repo root cannot be read or stdout cannot be written.
    pub fn invoke(self, app_home: &AppHome) -> eyre::Result<()> {
        let path = get_repo_root(app_home)?;
        stdout_line(path.display())
    }
}
