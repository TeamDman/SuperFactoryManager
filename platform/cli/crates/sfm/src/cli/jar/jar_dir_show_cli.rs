use facet::Facet;
use sfm_core::paths::AppHome;
use sfm_core::terminal_output::stdout_line;

/// Arguments for showing the configured jar directory path.
#[derive(Facet, Debug)]
pub struct JarDirShowArgs;

impl JarDirShowArgs {
    /// # Errors
    ///
    /// Returns an error if the configured jar directory cannot be read or stdout cannot be written.
    pub fn invoke(self, app_home: &AppHome) -> eyre::Result<()> {
        let path = super::jar_dir_cli::get_jar_dir(app_home)?;
        stdout_line(path.display())
    }
}
