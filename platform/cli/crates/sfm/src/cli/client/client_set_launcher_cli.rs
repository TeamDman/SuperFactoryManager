use facet::Facet;
use figue as args;
use sfm_core::paths::AppHome;
use std::path::PathBuf;

/// Arguments for setting the client launcher path.
#[derive(Facet, Debug)]
pub struct ClientSetLauncherArgs {
    /// Path to the launcher executable.
    #[facet(args::positional)]
    pub path: PathBuf,
}

impl ClientSetLauncherArgs {
    /// # Errors
    ///
    /// Returns an error if the launcher path cannot be validated or persisted.
    pub fn invoke(self, app_home: &AppHome) -> eyre::Result<()> {
        super::client_cli::set_launcher(&self.path, app_home)
    }
}
