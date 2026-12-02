//! Explicit, content-pinned external Java trust-store selection.
//!
//! The caller is responsible for deriving and approving the store. The SHA-256
//! identifies those approved bytes; it does not certify their CA policy.

use crate::file_identity;
use crate::source_projection;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::File;
use std::fs::{self};
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::OnceLock;

const STORE_ENV: &str = "SFM_JAVA_TRUST_STORE";
const DIGEST_ENV: &str = "SFM_JAVA_TRUST_SHA256";
const MAX_STORE_BYTES: u64 = 8 * 1024 * 1024;
const JVM_OVERRIDE_NAMES: [&str; 4] = [
    "JAVA_TOOL_OPTIONS",
    "JDK_JAVA_OPTIONS",
    "_JAVA_OPTIONS",
    "JDK_JAVAC_OPTIONS",
];

#[derive(Clone, Debug, Default)]
pub struct JavaTrustConfig(Arc<BTreeMap<Option<u32>, StoreSelection>>);

#[derive(Debug, Default)]
struct StoreSelection {
    path: Option<OsString>,
    digest: Option<OsString>,
    admitted: OnceLock<Result<Arc<JavaTrust>, String>>,
}

impl JavaTrustConfig {
    #[must_use]
    pub fn from_variables(variables: impl IntoIterator<Item = (OsString, OsString)>) -> Self {
        let mut stores = BTreeMap::<_, StoreSelection>::new();
        for (key, value) in variables {
            let Some(key) = key.to_str() else { continue };
            #[cfg(windows)]
            let key = key.to_ascii_uppercase();
            let (suffix, is_path) = if let Some(suffix) = key.strip_prefix(STORE_ENV) {
                (suffix, true)
            } else if let Some(suffix) = key.strip_prefix(DIGEST_ENV) {
                (suffix, false)
            } else {
                continue;
            };
            let major = if suffix.is_empty() {
                None
            } else {
                let Some(number) = suffix.strip_prefix('_') else {
                    continue;
                };
                let Ok(major) = number.parse::<u32>() else {
                    continue;
                };
                if major.to_string() != number {
                    continue;
                }
                Some(major)
            };
            let store = stores.entry(major).or_default();
            if is_path {
                store.path = Some(value);
            } else {
                store.digest = Some(value);
            }
        }
        Self(Arc::new(stores))
    }

    pub(crate) fn for_major(&self, major: u32) -> Result<Option<Arc<JavaTrust>>> {
        self.select(Some(major))
    }

    pub(super) fn inherits_java_options(&self, major: u32) -> bool {
        !self.0.contains_key(&Some(major)) && !self.0.contains_key(&None)
    }

    pub(crate) fn shared(&self) -> Result<Option<Arc<JavaTrust>>> {
        self.select(None)
    }

    fn select(&self, requested: Option<u32>) -> Result<Option<Arc<JavaTrust>>> {
        let Some((major, store)) = self
            .0
            .get_key_value(&requested)
            .or_else(|| self.0.get_key_value(&None))
        else {
            return Ok(None);
        };
        let admit = || -> Result<Arc<JavaTrust>> {
            let (Some(path), Some(digest)) = (&store.path, &store.digest) else {
                let suffix = major.map_or_else(String::new, |major| format!("_{major}"));
                eyre::bail!("{STORE_ENV}{suffix} and {DIGEST_ENV}{suffix} must be set together");
            };
            let digest = digest
                .to_str()
                .ok_or_else(|| eyre::eyre!("Java trust SHA-256 must be Unicode"))?;
            Ok(Arc::new(JavaTrust::capture(Path::new(path), digest)?))
        };
        let trust = store
            .admitted
            .get_or_init(|| admit().map_err(|error| format!("{error:#}")))
            .as_ref()
            .map_err(|error| eyre::eyre!("{error}"))?;
        Ok(Some(Arc::clone(trust)))
    }

    pub(crate) fn configure_java(
        &self,
        command: &mut Command,
        compiler: bool,
        major: u32,
    ) -> Result<Option<Arc<JavaTrust>>> {
        let selected = self.for_major(major)?;
        if let Some(trust) = &selected {
            if compiler {
                trust.apply_javac(command)?;
            } else {
                trust.apply_java(command)?;
            }
            tracing::info!(trust_store_sha256 = %trust.identity(), "selected explicit Java trust store");
        }
        Ok(selected)
    }
}

#[derive(Debug)]
pub(crate) struct JavaTrust {
    path: PathBuf,
    sha256: String,
    held: File,
    identity: file_identity::FileIdentity,
}

impl JavaTrust {
    pub(crate) fn recheck_optional(trust: Option<&Self>) -> Result<()> {
        if let Some(trust) = trust {
            trust.recheck()?;
        }
        Ok(())
    }

    pub(crate) fn capture(path: &Path, sha256: &str) -> Result<Self> {
        ensure!(path.is_absolute(), "Java trust store path must be absolute");
        // The same path must be representable in JAVA_TOOL_OPTIONS for a nested
        // Cargo/Java producer, without creating another launcher option.
        Self::property_path(path)?;
        let digest = sha256
            .strip_prefix("sha256:")
            .unwrap_or(sha256)
            .to_ascii_lowercase();
        ensure!(
            digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
            "Java trust store identity must be a SHA-256 digest"
        );
        let metadata = fs::symlink_metadata(path)?;
        ensure!(
            metadata.is_file()
                && !metadata.file_type().is_symlink()
                && metadata.len() <= MAX_STORE_BYTES
                && metadata.len() != 0,
            "Java trust store must be a bounded, nonempty regular file, not a symlink"
        );
        let path = dunce::canonicalize(path)?;
        Self::property_path(&path)?;
        let mut options = File::options();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
            use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
            options
                .share_mode(FILE_SHARE_READ.0)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        };
        let held = options.open(&path)?;
        let identity = file_identity::file_identity(&held)?;
        let trust = Self {
            path,
            sha256: digest,
            held,
            identity,
        };
        trust.verify_bytes(&trust.held)?;
        trust.open_selected()?;
        Ok(trust)
    }

    pub(crate) fn identity(&self) -> String {
        format!("sha256:{}", self.sha256)
    }

    pub(crate) fn recheck(&self) -> Result<()> {
        #[cfg(windows)]
        self.open_selected()?;
        #[cfg(not(windows))]
        {
            let opened = self.open_selected()?;
            self.verify_bytes(&opened)?;
            self.open_selected()?;
        }
        Ok(())
    }

    fn open_selected(&self) -> Result<File> {
        let metadata = fs::symlink_metadata(&self.path)?;
        ensure!(
            metadata.is_file()
                && !metadata.file_type().is_symlink()
                && metadata.len() != 0
                && metadata.len() <= MAX_STORE_BYTES,
            "selected Java trust store is no longer a bounded regular file"
        );
        let opened = File::open(&self.path)?;
        ensure!(
            file_identity::file_identity(&opened)? == self.identity,
            "selected Java trust store file identity changed"
        );
        Ok(opened)
    }

    fn verify_bytes(&self, opened: &File) -> Result<()> {
        let mut bytes = Vec::new();
        opened.take(MAX_STORE_BYTES + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 <= MAX_STORE_BYTES
                && source_projection::provenance::sha256(&bytes) == self.identity(),
            "selected Java trust store bytes changed or do not match the approved SHA-256"
        );
        Ok(())
    }

    fn clean_overrides(command: &mut Command) {
        for name in JVM_OVERRIDE_NAMES {
            command.env_remove(name);
        }
    }

    fn property_path(path: &Path) -> Result<String> {
        let text = path
            .to_str()
            .ok_or_else(|| eyre::eyre!("Java trust store path must be Unicode"))?;
        let text = if cfg!(windows) {
            text.replace('\\', "/")
        } else {
            text.to_owned()
        };
        ensure!(
            !text.contains(['\0', '\r', '\n', '\'', '"', '\\']),
            "Java trust store path cannot be safely represented in nested JVM options"
        );
        Ok(text)
    }

    /// Add only the two trust-store properties after the caller's admission.
    pub(crate) fn apply_java(&self, command: &mut Command) -> Result<()> {
        self.recheck()?;
        Self::clean_overrides(command);
        command
            .arg(format!(
                "-Djavax.net.ssl.trustStore={}",
                Self::property_path(&self.path)?
            ))
            .arg("-Djavax.net.ssl.trustStorePassword=changeit");
        Ok(())
    }

    pub(crate) fn apply_javac(&self, command: &mut Command) -> Result<()> {
        self.recheck()?;
        Self::clean_overrides(command);
        command
            .arg(format!(
                "-J-Djavax.net.ssl.trustStore={}",
                Self::property_path(&self.path)?
            ))
            .arg("-J-Djavax.net.ssl.trustStorePassword=changeit");
        Ok(())
    }

    /// The Cargo producer starts JVMs itself, so carry the pinned properties
    /// only in that child environment; do not change the parent environment.
    pub(crate) fn apply_nested(&self, command: &mut Command) -> Result<()> {
        self.recheck()?;
        Self::clean_overrides(command);
        command.env(
            "JAVA_TOOL_OPTIONS",
            format!(
                "\"-Djavax.net.ssl.trustStore={}\" -Djavax.net.ssl.trustStorePassword=changeit",
                Self::property_path(&self.path)?
            ),
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source_projection::provenance::sha256;

    #[test]
    fn verifies_identity_and_refuses_changed_or_replaced_store() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("trust store");
        fs::write(&path, b"original")?;
        let hash = sha256(b"original");
        let trust = JavaTrust::capture(&path, &hash)?;
        assert_eq!(trust.identity(), hash);
        let mut nested = Command::new("unused");
        trust.apply_nested(&mut nested)?;
        let options = nested
            .get_envs()
            .find(|(name, _)| *name == "JAVA_TOOL_OPTIONS")
            .and_then(|(_, value)| value)
            .unwrap()
            .to_string_lossy();
        assert!(options.contains("trust store\""));
        #[cfg(windows)]
        assert_held_trust_store_can_be_written_after_release(&path, trust)?;
        #[cfg(not(windows))]
        {
            fs::write(&path, b"modified")?;
            assert!(trust.recheck().is_err());
            fs::remove_file(&path)?;
            fs::write(&path, b"original")?;
            assert!(trust.recheck().is_err());
        }
        Ok(())
    }

    #[cfg(windows)]
    fn assert_held_trust_store_can_be_written_after_release(
        path: &Path,
        trust: JavaTrust,
    ) -> Result<()> {
        assert_eq!(
            fs::write(path, b"modified").unwrap_err().raw_os_error(),
            Some(32)
        );
        assert_eq!(fs::remove_file(path).unwrap_err().raw_os_error(), Some(32));
        trust.recheck()?;
        drop(trust);
        fs::write(path, b"modified").map_err(Into::into)
    }

    #[test]
    fn rejects_unpinned_or_unsafe_path() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("unsafe\"name");
        let error = JavaTrust::capture(&path, &"00".repeat(32)).unwrap_err();
        assert!(error.to_string().contains("cannot be safely represented"));
        let path = root.path().join("safe");
        fs::write(&path, b"bytes")?;
        drop(JavaTrust::capture(&path, &"00".repeat(32)).unwrap_err());
        drop(JavaTrust::capture(Path::new("relative"), &"00".repeat(32)).unwrap_err());
        Ok(())
    }

    #[test]
    fn trust_is_lazy_and_independent_for_each_invocation() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("store");
        fs::write(&path, b"reviewed store")?;
        let hash = source_projection::provenance::sha256(b"reviewed store");
        let selected = JavaTrustConfig::from_variables([
            (STORE_ENV.into(), path.as_os_str().to_owned()),
            (DIGEST_ENV.into(), hash.clone().into()),
            (
                format!("{STORE_ENV}_21").into(),
                path.as_os_str().to_owned(),
            ),
        ]);
        let first = selected.for_major(17)?.unwrap();
        assert_eq!(first.identity(), hash);
        assert!(Arc::ptr_eq(&first, &selected.for_major(25)?.unwrap()));
        drop(selected.for_major(21).unwrap_err());
        let independent = JavaTrustConfig::from_variables([
            (format!("{STORE_ENV}_21").into(), path.into_os_string()),
            (format!("{DIGEST_ENV}_21").into(), hash.into()),
        ]);
        assert!(independent.for_major(17)?.is_none());
        assert!(independent.for_major(21)?.is_some());
        drop(selected.for_major(21).unwrap_err());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    #[ignore = "Requires explicit Java, filtered store, CA policy and allowed HTTPS destination"]
    fn nested_java_uses_pinned_store_for_https() -> Result<()> {
        let env = |name: &str| -> Result<String> { Ok(std::env::var(name)?) };
        let java: String = env("SFM_TEST_TRUST_JAVA")?;
        let source: String = env("SFM_TEST_TRUST_STORE")?;
        let denied: String = env("SFM_TEST_TRUST_DENIED_SHA256")?;
        let proxy: String = env("SFM_TEST_TRUST_PROXY_HOST")?;
        let proxy_port: String = env("SFM_TEST_TRUST_PROXY_PORT")?;
        let proxy_ca: String = env("SFM_TEST_TRUST_PROXY_CA")?;
        let url: String = env("SFM_TEST_TRUST_URL")?;
        let root = tempfile::tempdir()?;
        let path = root.path().join("trust store with spaces");
        fs::copy(source, &path)?;
        let hash = crate::source_projection::provenance::sha256(&fs::read(&path)?);
        let trust = JavaTrust::capture(&path, &hash)?;
        let probe = root.path().join("JavaTrustProbe.java");
        fs::write(
            &probe,
            include_str!("../../tests/fixtures/JavaTrustProbe.java"),
        )?;
        for nested in [false, true] {
            let mut command = if nested {
                let mut command = Command::new("sh");
                command.args(["-c", "exec \"$@\"", "nested-producer", &java]);
                command
            } else {
                Command::new(&java)
            };
            command.env(
                "_JAVA_OPTIONS",
                "-agentlib:sfm_invalid_override_must_be_removed",
            );
            if nested {
                trust.apply_nested(&mut command)?;
            } else {
                trust.apply_java(&mut command)?;
            }
            command
                .arg(format!("-Dhttps.proxyHost={proxy}"))
                .arg(format!("-Dhttps.proxyPort={proxy_port}"))
                .arg(&probe)
                .args([&denied, &proxy_ca, &url]);
            let result = command.output()?;
            trust.recheck()?;
            ensure!(
                result.status.success(),
                "JVM probe failed (nested={nested}): {}",
                String::from_utf8_lossy(&result.stderr)
            );
            ensure!(
                String::from_utf8_lossy(&result.stdout)
                    .contains("denied=0 expected_ca=present https=200"),
                "JVM probe did not report the expected filtered HTTPS result"
            );
        }
        Ok(())
    }
}
