use facet::Facet;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_build::jdk::list_jdks;
use sfm_core::jdk_preferences::JdkPreferenceRegistry;
use sfm_core::paths::AppHome;
use sfm_core::terminal_output::stdout_line;

/// Arguments for listing registered and discovered JDKs.
#[derive(Facet, Debug)]
pub struct JdkListArgs;

impl JdkListArgs {
    /// # Errors
    /// Returns an error if preferences, discovery or output cannot be read.
    pub fn invoke(
        self,
        host: &MinecraftToolchainEnvironment,
        app_home: &AppHome,
    ) -> eyre::Result<()> {
        let preferences = JdkPreferenceRegistry::new(app_home).list()?;
        if preferences.is_empty() {
            stdout_line("No machine-local JDK preferences registered.")?;
        } else {
            stdout_line("Registered JDK locators (lockfile compatibility is checked separately):")?;
            for entry in preferences {
                stdout_line(format!(
                    "{} -> {} (Java {}, {}, {})",
                    entry.id, entry.home, entry.version, entry.vendor, entry.build
                ))?;
            }
        }

        let jdks = list_jdks(host)?;
        if jdks.is_empty() {
            stdout_line("No JDKs discovered.")?;
            return Ok(());
        }

        stdout_line(format!(
            "{:<6} {:<5} {:<12} {:<16} Home",
            "Java", "JBR", "Source", "Javac"
        ))?;
        for jdk in jdks {
            let home = jdk
                .home
                .as_ref()
                .map_or_else(|| "<PATH>".to_string(), |home| home.display().to_string());
            stdout_line(format!(
                "{:<6} {:<5} {:<12} {:<16} {}",
                jdk.major_version,
                if jdk.is_jbr { "yes" } else { "no" },
                jdk.source,
                jdk.javac_executable.display(),
                home
            ))?;
        }
        Ok(())
    }
}
