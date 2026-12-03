use eyre::Context;
use eyre::ensure;
use facet::Facet;
use figue as args;
use sfm_core::paths::AppHome;
use sfm_core::paths::InvocationDirectory;
use sfm_core::terminal_output::stdout_line;
use sfm_projection::projection_definitions::CATALOG_PATH;
use std::io::Write;
use std::path::PathBuf;
use tracing::info;
use tracing::warn;

/// Arguments for setting the configured repo root.
#[derive(Facet, Debug)]
pub struct RepoRootSetArgs {
    /// The path to the repo root.
    #[facet(args::positional)]
    pub path: PathBuf,
}

impl RepoRootSetArgs {
    /// # Errors
    ///
    /// Returns an error if the path cannot be canonicalized or persisted.
    pub fn invoke_in(
        self,
        invocation_dir: &InvocationDirectory<'_>,
        app_home: &AppHome,
    ) -> eyre::Result<()> {
        let requested = invocation_dir.resolve(&self.path)?;
        let canonical = dunce::canonicalize(&requested)
            .wrap_err_with(|| format!("Failed to canonicalize path: {}", requested.display()))?;
        ensure!(
            canonical.is_dir(),
            "Repo root must be an existing directory: {}",
            canonical.display()
        );
        if !canonical.join(CATALOG_PATH).is_file() {
            warn!(
                repo_root = %canonical.display(),
                catalog_path = CATALOG_PATH,
                "Configured repo root does not contain a projection catalog; projection commands expect an SFM checkout containing platform/minecraft/projections.json"
            );
        }
        let repo_root_file = app_home.file_path(super::repo_root_cli::REPO_ROOT_FILE);

        app_home.ensure_dir()?;

        let mut staged = tempfile::NamedTempFile::new_in(&app_home.0)?;
        writeln!(staged, "{}", canonical.display())?;
        staged.as_file_mut().sync_all()?;
        staged
            .persist(&repo_root_file)
            .map_err(|error| error.error)
            .wrap_err("Failed to write repo root file")?;

        info!("Set repo root to: {}", canonical.display());
        stdout_line(canonical.display())
    }
}

#[cfg(test)]
mod tests {
    use super::RepoRootSetArgs;
    use sfm_core::paths::AppHome;
    use sfm_core::paths::InvocationDirectory;
    use sfm_core::repo_root::get_repo_root;
    use std::fs::create_dir;
    use std::path::PathBuf;

    #[test]
    fn relative_repo_root_is_persisted_from_the_invocation_directory() -> eyre::Result<()> {
        let fixture = tempfile::tempdir()?;
        let invocation_dir = InvocationDirectory::new(fixture.path())?;
        let checkout = fixture.path().join("checkout");
        create_dir(&checkout)?;
        let app_home = AppHome(fixture.path().join("settings"));
        RepoRootSetArgs {
            path: PathBuf::from("checkout"),
        }
        .invoke_in(&invocation_dir, &app_home)?;
        assert_eq!(get_repo_root(&app_home)?, dunce::canonicalize(checkout)?);
        Ok(())
    }
}
