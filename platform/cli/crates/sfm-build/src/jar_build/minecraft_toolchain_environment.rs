use super::container_control_cli;
#[cfg(any(windows, target_os = "linux"))]
use super::nfrt_producer_slots::NfrtProducerSlots;
#[cfg(windows)]
use super::sdk_digest_inventory::SdkDigestInventories;
use super::vox_producer_contract::AMBIENT_CONTROLS;
use crate::invocation_executable::InvocationExecutable;
use std::collections::BTreeMap;
use std::env::split_paths;
use std::ffi::OsStr;
use std::ffi::OsString;
use std::fmt;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::OnceLock;

/// Inputs captured at CLI startup for locating JDKs, preparing Minecraft sources,
/// and launching Java and container tools. Clones share this invocation's inputs.
///
/// JDK discovery uses the captured environment and resolved PATH directories.
/// Child processes receive the same Java controls that dependency preparation checked.
#[derive(Clone, Default)]
pub struct MinecraftToolchainEnvironment {
    /// Each cold `NeoForm` build runs a host JVM and a tool JVM together.
    #[cfg(any(windows, target_os = "linux"))]
    pub(super) nfrt_producer_slots: Arc<NfrtProducerSlots>,
    #[cfg(windows)]
    pub(crate) sdk_digest_inventories: Arc<SdkDigestInventories>,
    /// Recognized build and tool-discovery variables, including explicitly empty values.
    build_variables: Arc<BTreeMap<&'static str, OsString>>,
    /// The running SFM binary used by detached launches and Linux toolchain exports.
    pub sfm_executable: InvocationExecutable,
    /// Workspace for source preparation, optionally shortened on Windows.
    source_build_work_dir: Option<Arc<PathBuf>>,
    invocation_temp_dir: Option<Arc<PathBuf>>,
    /// Executable search directories, resolved relative to the startup directory.
    pub executable_search_dirs: Arc<[PathBuf]>,
    /// Resolves the selected container CLI manifest once for all callers in this invocation.
    container_control_executable: Arc<OnceLock<Result<PathBuf, String>>>,
}

impl fmt::Debug for MinecraftToolchainEnvironment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.build_variables.keys()).finish()
    }
}

impl MinecraftToolchainEnvironment {
    pub fn observe(&mut self, key: &OsStr, value: &OsStr) {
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
                "SFM_SUPPORT_SOURCE_ROOT",
                "SFM_CONTAINER_CONTROL_CLI_MANIFEST",
                "SFM_AGENT_DERIVED_EXPORT_ROOT",
                "SFM_NEOFORM_FORCE_BINARY",
            ])
            .find(|name| {
                if cfg!(windows) {
                    key.eq_ignore_ascii_case(name)
                } else {
                    key == *name
                }
            });
        if let Some(name) = name {
            Arc::make_mut(&mut self.build_variables).insert(name, value.to_owned());
        }
    }

    #[must_use]
    pub fn value(&self, name: &str) -> Option<OsString> {
        self.build_variables.get(name).cloned()
    }

    pub(crate) fn present(&self, name: &str) -> bool {
        self.build_variables.contains_key(name)
    }

    pub(crate) fn container_control_cli(&self) -> eyre::Result<Option<&Path>> {
        let Some(requested) = self
            .build_variables
            .get("SFM_CONTAINER_CONTROL_CLI_MANIFEST")
        else {
            return Ok(None);
        };
        self.container_control_executable
            .get_or_init(|| {
                container_control_cli::selected(Path::new(requested))
                    .map_err(|err| format!("{err:#}"))
            })
            .as_ref()
            .map(|path| Some(path.as_path()))
            .map_err(|err| eyre::eyre!("{err}"))
    }

    pub fn select_paths(&mut self, invocation_dir: &Path, temporary_directory: PathBuf) {
        self.executable_search_dirs =
            self.build_variables
                .get("PATH")
                .map_or_else(Arc::default, |path| {
                    split_paths(path)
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
        self.source_build_work_dir =
            Some(explicit.map_or_else(|| Arc::clone(&temporary_directory), Arc::new));
        self.invocation_temp_dir = Some(temporary_directory);
    }

    pub(crate) fn temporary_directory(&self) -> eyre::Result<&Path> {
        self.invocation_temp_dir
            .as_deref()
            .map(PathBuf::as_path)
            .ok_or_else(|| eyre::eyre!("temporary directory was not selected for this invocation"))
    }

    pub(crate) fn source_build_root(&self) -> eyre::Result<&Path> {
        self.source_build_work_dir
            .as_deref()
            .map(PathBuf::as_path)
            .ok_or_else(|| eyre::eyre!("source-build root was not selected for this invocation"))
    }

    pub(crate) fn local_cache_home(&self) -> Option<&Path> {
        self.build_variables
            .get("USERPROFILE")
            .or_else(|| self.build_variables.get("HOME"))
            .map(Path::new)
    }

    pub fn configure_java_process(&self, command: &mut Command) {
        self.configure_child(command, &AMBIENT_CONTROLS);
    }

    /// Pin the child's inherited controls to the same values checked at admission.
    pub(crate) fn configure_child(&self, command: &mut Command, controls: &[&str]) {
        for &key in controls {
            if let Some(value) = self.build_variables.get(key) {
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
        let mut host = MinecraftToolchainEnvironment::default();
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
