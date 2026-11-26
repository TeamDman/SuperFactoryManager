use super::vox_producer_contract::AMBIENT_CONTROLS;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::ffi::OsString;
use std::fmt;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

/// The host settings used to select local artifacts and launch native build tools.
#[derive(Clone, Default)]
pub struct HostEnvironment {
    variables: Arc<BTreeMap<&'static str, OsString>>,
    pub(crate) executable: crate::cli::invocation_executable::InvocationExecutable,
    source_build_root: Option<Arc<PathBuf>>,
    temporary_directory: Option<Arc<PathBuf>>,
    pub(crate) search_directories: Arc<[PathBuf]>,
    container_control_cli: Arc<std::sync::OnceLock<Result<PathBuf, String>>>,
}

impl fmt::Debug for HostEnvironment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.variables.keys()).finish()
    }
}

impl HostEnvironment {
    pub(crate) fn observe(&mut self, key: &OsStr, value: &OsStr) {
        let Some(key) = key.to_str() else { return };
        let name = AMBIENT_CONTROLS
            .into_iter()
            .chain([
                "USERPROFILE",
                "HOME",
                "JAVA_HOME",
                "JDK_HOME",
                "ProgramFiles",
                "ProgramFiles(x86)",
                "PATH",
                "SFM_SOURCE_BUILD_ROOT",
                "SystemDrive",
                "SFM_CONTAINER_SESSION_SECONDS",
                "SFM_CONTAINER_CONTROL_CLI_MANIFEST",
                "SFM_AGENT_DERIVED_EXPORT_ROOT",
            ])
            .find(|name| {
                if cfg!(windows) {
                    key.eq_ignore_ascii_case(name)
                } else {
                    key == *name
                }
            });
        if let Some(name) = name {
            Arc::make_mut(&mut self.variables).insert(name, value.to_owned());
        }
    }

    pub(crate) fn value(&self, name: &str) -> Option<OsString> {
        self.variables.get(name).cloned()
    }

    pub(crate) fn present(&self, name: &str) -> bool {
        self.variables.contains_key(name)
    }

    pub(crate) fn container_control_cli(&self) -> eyre::Result<Option<&Path>> {
        let Some(requested) = self.variables.get("SFM_CONTAINER_CONTROL_CLI_MANIFEST") else {
            return Ok(None);
        };
        self.container_control_cli
            .get_or_init(|| {
                super::container_control_cli::selected(Path::new(requested))
                    .map_err(|err| format!("{err:#}"))
            })
            .as_ref()
            .map(|path| Some(path.as_path()))
            .map_err(|err| eyre::eyre!("{err}"))
    }

    pub(crate) fn select_paths(&mut self, invocation_dir: &Path, temporary_directory: PathBuf) {
        self.search_directories = self
            .variables
            .get("PATH")
            .map_or_else(Arc::default, |path| {
                std::env::split_paths(path)
                    .map(|entry| invocation_dir.join(entry))
                    .collect()
            });
        let explicit = self
            .value("SFM_SOURCE_BUILD_ROOT")
            .filter(|value| !value.is_empty())
            .map(|value| invocation_dir.join(value));
        #[cfg(windows)]
        let explicit = explicit.or_else(|| {
            let drive = self.value("SystemDrive")?;
            let drive = drive.to_string_lossy();
            let short = PathBuf::from(format!(r"{}\tmp", drive.trim_end_matches(['\\', '/'])));
            short.is_dir().then_some(short)
        });
        let temporary_directory = Arc::new(temporary_directory);
        self.source_build_root =
            Some(explicit.map_or_else(|| Arc::clone(&temporary_directory), Arc::new));
        self.temporary_directory = Some(temporary_directory);
    }

    pub(crate) fn temporary_directory(&self) -> eyre::Result<&Path> {
        self.temporary_directory
            .as_deref()
            .map(PathBuf::as_path)
            .ok_or_else(|| eyre::eyre!("temporary directory was not selected for this invocation"))
    }

    pub(crate) fn source_build_root(&self) -> eyre::Result<&Path> {
        self.source_build_root
            .as_deref()
            .map(PathBuf::as_path)
            .ok_or_else(|| eyre::eyre!("source-build root was not selected for this invocation"))
    }

    pub(crate) fn local_cache_home(&self) -> Option<&Path> {
        self.variables
            .get("USERPROFILE")
            .or_else(|| self.variables.get("HOME"))
            .map(Path::new)
    }

    pub(crate) fn configure_java_process(&self, command: &mut Command) {
        self.configure_child(command, &AMBIENT_CONTROLS);
    }

    /// Pin the child's inherited controls to the same values checked at admission.
    pub(crate) fn configure_child(&self, command: &mut Command, controls: &[&str]) {
        for &key in controls {
            if let Some(value) = self.variables.get(key) {
                command.env(key, value);
            } else {
                command.env_remove(key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retains_only_recognized_settings_and_redacts_values() {
        let mut host = HostEnvironment::default();
        host.observe(OsStr::new("JAVA_TOOL_OPTIONS"), OsStr::new("private"));
        host.observe(OsStr::new("JDK_JAVA_OPTIONS"), OsStr::new(""));
        host.observe(OsStr::new("UNRELATED_SECRET"), OsStr::new("private"));
        host.observe(OsStr::new("HOME"), OsStr::new("fallback"));
        host.observe(OsStr::new("USERPROFILE"), OsStr::new("preferred"));
        assert!(host.present("JDK_JAVA_OPTIONS"));
        assert!(!host.present("UNRELATED_SECRET"));
        assert!(!format!("{host:?}").contains("private"));
        assert_eq!(host.local_cache_home(), Some(Path::new("preferred")));
        let mut child = Command::new("fixture");
        host.configure_child(&mut child, &["JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS"]);
        let inherited: BTreeMap<_, _> = child.get_envs().collect();
        assert_eq!(
            inherited[OsStr::new("JAVA_TOOL_OPTIONS")],
            Some(OsStr::new("private"))
        );
        assert_eq!(inherited[OsStr::new("_JAVA_OPTIONS")], None);
    }
}
