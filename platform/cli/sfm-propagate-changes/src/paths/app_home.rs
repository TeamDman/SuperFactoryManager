use super::InvocationDirectory;
use std::fs::create_dir_all;
use std::ops::Deref;
use std::path::Path;
use std::path::PathBuf;

/// Helper that holds the application home directory and provides helper methods
#[derive(Clone, Debug, PartialEq)]
pub struct AppHome(pub PathBuf);

impl AppHome {
    /// Returns a `PathBuf` for a filename under the app config dir
    #[must_use]
    pub fn file_path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Create directories for the app home if needed
    ///
    /// # Errors
    ///
    /// This function will return an error if creating the directories fails.
    pub fn ensure_dir(&self) -> eyre::Result<()> {
        create_dir_all(&self.0)?;
        Ok(())
    }

    /// Resolve the `AppHome` according to the same rules used previously:
    /// * If [`super::APP_HOME_ENV_VAR`] env var is set, resolve it against the invocation directory
    /// * Otherwise use the platform `ProjectDirs::config_dir()`
    ///
    /// # Errors
    ///
    /// This function will return an error if the config directory cannot be determined.
    pub(crate) fn resolve(
        invocation_dir: &InvocationDirectory<'_>,
        override_dir: Option<&Path>,
        platform_default: Option<&Path>,
    ) -> eyre::Result<AppHome> {
        if let Some(path) = override_dir {
            return Ok(AppHome(invocation_dir.resolve(path)?));
        }
        platform_default
            .map(|path| AppHome(path.to_owned()))
            .ok_or_else(|| eyre::eyre!("Could not determine config directory"))
    }
}

impl Deref for AppHome {
    type Target = Path;

    fn deref(&self) -> &Self::Target {
        self.0.as_path()
    }
}

impl From<&AppHome> for PathBuf {
    fn from(app_home: &AppHome) -> Self {
        app_home.0.clone()
    }
}
