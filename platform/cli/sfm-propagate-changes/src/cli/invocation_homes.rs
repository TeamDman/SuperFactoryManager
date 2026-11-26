use crate::jar_build::java_trust::JavaTrustConfig;
use crate::paths::AppHome;
#[cfg(test)]
use crate::paths::CACHE_ROOT_FILE;
use crate::paths::CacheHome;
use crate::paths::CacheHomeRequired;
use crate::paths::CacheHomeSource;
use crate::paths::SelectedCacheHome;
use eyre::Report;
use eyre::Result;
use eyre::eyre;
use std::ffi::OsStr;
use std::ffi::OsString;

#[derive(Default)]
struct ProcessArguments(Vec<String>);

impl std::fmt::Debug for ProcessArguments {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProcessArguments")
            .field("count", &self.0.len())
            .finish()
    }
}

/// Homes selected at the CLI boundary for one invocation.
///
/// A failed cache selection is retained so cache-root repair and commands that
/// only need application settings can still run. Accessors perform no discovery.
#[derive(Debug)]
pub struct InvocationHomes {
    container_cargo_home: Option<std::path::PathBuf>,
    arguments: ProcessArguments,
    discovery: crate::curseforge::CurseforgeDiscovery,
    github_notes_directory: Option<std::path::PathBuf>,
    app_home: AppHome,
    cache_home: Result<SelectedCacheHome>,
    host: crate::jar_build::HostEnvironment,
    java_trust: JavaTrustConfig,
    search_path: OsString,
    legacy_definition_pipeline: bool,
}

impl InvocationHomes {
    pub(crate) fn with_arguments(mut self, arguments: Vec<String>) -> Self {
        self.arguments = ProcessArguments(arguments);
        self
    }

    pub(crate) fn arguments(&self) -> &[String] {
        &self.arguments.0
    }

    #[must_use]
    pub fn new(app_home: AppHome, cache_home: Result<CacheHome>) -> Self {
        Self::new_selected(
            app_home,
            cache_home.map(|home| SelectedCacheHome {
                home,
                source: CacheHomeSource::Supplied,
            }),
        )
    }

    #[must_use]
    pub fn new_selected(app_home: AppHome, cache_home: Result<SelectedCacheHome>) -> Self {
        Self {
            arguments: ProcessArguments::default(),
            discovery: Default::default(),
            github_notes_directory: None,
            container_cargo_home: None,
            app_home,
            cache_home,
            host: Default::default(),
            java_trust: JavaTrustConfig::default(),
            search_path: OsString::new(),
            legacy_definition_pipeline: false,
        }
    }

    pub(crate) fn with_discovery(
        mut self,
        discovery: crate::curseforge::CurseforgeDiscovery,
    ) -> Self {
        self.discovery = discovery;
        self
    }

    pub(crate) fn discovery(&self) -> &crate::curseforge::CurseforgeDiscovery {
        &self.discovery
    }

    pub(crate) fn with_github_notes_directory(mut self, directory: std::path::PathBuf) -> Self {
        self.github_notes_directory = Some(directory);
        self
    }

    pub(crate) fn github_notes_directory(&self) -> Result<&std::path::Path> {
        self.github_notes_directory
            .as_deref()
            .ok_or_else(|| eyre!("GitHub release notes directory was not supplied"))
    }

    pub(crate) fn with_container_cargo_home(mut self, home: Option<std::path::PathBuf>) -> Self {
        self.container_cargo_home = home;
        self
    }

    pub(crate) fn container_cargo_home(&self) -> Option<&std::path::Path> {
        self.container_cargo_home.as_deref()
    }

    pub(crate) fn with_executable(mut self, path: std::path::PathBuf) -> Self {
        self.host.executable = super::invocation_executable::InvocationExecutable::at(
            path,
            cfg!(target_os = "linux")
                && (self.host.present("SFM_CONTAINER_CONTROL_CLI_MANIFEST")
                    || self.host.present("SFM_AGENT_DERIVED_EXPORT_ROOT")),
        );
        self
    }

    pub(crate) fn executable(&self) -> &super::invocation_executable::InvocationExecutable {
        &self.host.executable
    }

    pub(crate) fn with_process_options(
        mut self,
        search_path: OsString,
        legacy_definition_pipeline: bool,
    ) -> Self {
        self.search_path = search_path;
        self.legacy_definition_pipeline = legacy_definition_pipeline;
        self
    }

    pub(crate) fn search_path(&self) -> &OsStr {
        &self.search_path
    }

    pub(crate) fn legacy_definition_pipeline(&self) -> bool {
        self.legacy_definition_pipeline
    }

    pub(crate) fn with_build_environment(
        mut self,
        host: crate::jar_build::HostEnvironment,
        java_trust: JavaTrustConfig,
    ) -> Self {
        self.host = host;
        self.java_trust = java_trust;
        self
    }

    #[must_use]
    pub fn host(&self) -> &crate::jar_build::HostEnvironment {
        &self.host
    }

    pub(crate) fn java_trust(&self) -> &JavaTrustConfig {
        &self.java_trust
    }

    /// # Errors
    /// Returns the cache-selection failure captured at startup.
    pub fn selected_cache_home(&self) -> Result<&SelectedCacheHome> {
        self.cache_home
            .as_ref()
            .map_err(|error| eyre!("Cannot resolve SFM cache root: {error:#}"))
    }

    /// Copyable access to a successful startup selection for optional core inputs.
    #[must_use]
    pub fn available_cache_home(&self) -> Option<&CacheHome> {
        self.cache_home
            .as_ref()
            .ok()
            .map(|selection| &selection.home)
    }

    pub(crate) fn explain_cache_error(&self, error: Report) -> Report {
        if error.is::<CacheHomeRequired>()
            && let Err(selection) = &self.cache_home
        {
            return eyre!("Cannot resolve SFM cache root: {selection:#}").wrap_err(error);
        }
        error
    }

    #[must_use]
    pub fn app_home(&self) -> &AppHome {
        &self.app_home
    }

    /// # Errors
    /// Returns the cache-selection failure captured at startup.
    pub fn cache_home(&self) -> Result<&CacheHome> {
        Ok(&self.selected_cache_home()?.home)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cancellation::CancellationToken;
    use crate::cli::Cli;
    use crate::paths::InvocationDirectory;
    use std::fs;
    use std::sync::Arc;
    use std::sync::Barrier;
    use std::thread;

    fn parse(arguments: &[&str]) -> Cli {
        figue::from_slice::<Cli>(arguments)
            .into_result()
            .unwrap()
            .get_silent()
    }

    #[test]
    fn invocations_keep_independent_homes_on_parallel_threads() -> Result<()> {
        let temporary = tempfile::tempdir()?;
        let barrier = Arc::new(Barrier::new(2));
        let threads = ["first", "second"].map(|name| {
            let root = temporary.path().join(name);
            let barrier = barrier.clone();
            thread::spawn(move || -> Result<()> {
                let app_home = AppHome(root.join("settings"));
                let cache_home = CacheHome(root.join("cache"));
                let homes = InvocationHomes::new(app_home, Ok(cache_home.clone()));
                let invocation_dir = InvocationDirectory::new(&root)?;
                barrier.wait();
                let logging = parse(&["home", "path"]).logging_config(&invocation_dir, &homes)?;
                assert_eq!(logging.json_log_directory, Some(cache_home.join("logs")));
                assert_eq!(homes.cache_home()?.0, cache_home.0);
                Ok(())
            })
        });
        for worker in threads {
            worker.join().expect("home fixture thread")?;
        }
        assert!(!temporary.path().join("logs").exists());
        Ok(())
    }

    #[test]
    fn invalid_cache_selection_does_not_block_settings_or_cache_repair() -> Result<()> {
        let temporary = tempfile::tempdir()?;
        let app_home = AppHome(temporary.path().join("settings"));
        app_home.ensure_dir()?;
        let config = app_home.file_path(CACHE_ROOT_FILE);
        fs::write(&config, "invalid cache selection")?;
        let homes = InvocationHomes::new(app_home.clone(), Err(eyre!("fixture cache is invalid")));
        let invocation_dir = InvocationDirectory::new(temporary.path())?;
        assert!(
            homes
                .cache_home()
                .unwrap_err()
                .to_string()
                .contains("fixture cache is invalid")
        );
        assert_eq!(
            parse(&["home", "path"])
                .logging_config(&invocation_dir, &homes)?
                .json_log_directory,
            Some(app_home.file_path("logs"))
        );
        parse(&["cache", "root", "unset"]).invoke_in(
            CancellationToken::new(),
            temporary.path(),
            &homes,
        )?;
        assert!(!config.exists());
        // Repair must not perform another selection within the same invocation.
        assert!(homes.cache_home().is_err());
        let error = homes.explain_cache_error(CacheHomeRequired.into());
        assert!(format!("{error:#}").contains("fixture cache is invalid"));
        let unrelated = homes.explain_cache_error(eyre!("unrelated failure"));
        assert_eq!(unrelated.to_string(), "unrelated failure");
        assert!(!temporary.path().join("cache").exists());
        Ok(())
    }
}
