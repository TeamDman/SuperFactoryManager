use facet::Facet;
use figue as args;
use sfm_core::jdk_preferences::JdkPreferenceRegistry;
use sfm_core::paths::AppHome;
use sfm_core::terminal_output::stdout_line;

/// Remove only the machine-local mapping; keep the JDK installation.
#[derive(Facet, Debug)]
pub struct JdkRemoveArgs {
    #[facet(args::positional)]
    pub id: String,
}

impl JdkRemoveArgs {
    /// # Errors
    /// Fails if preferences are corrupt or the logical ID is absent.
    pub fn invoke(self, app_home: &AppHome) -> eyre::Result<()> {
        let removed = JdkPreferenceRegistry::new(app_home).remove(&self.id)?;
        stdout_line(format!(
            "Removed {} mapping; JDK files retained at {}",
            removed.id, removed.home
        ))
    }
}
