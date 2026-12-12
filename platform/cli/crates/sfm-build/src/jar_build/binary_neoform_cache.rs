use super::binary_neoform_manifest::BinaryNeoformManifest;
use super::local_dependency_cache::environment_allows_reuse;
use super::local_dependency_key::LocalDependencyKey;
use crate::artifact_lock::ArtifactLock;
use crate::cancellation::CancellationToken;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::source_projection::checked_path::is_reparse;
use crate::source_projection::provenance::sha256;
use eyre::Context as _;
use eyre::Result;
use eyre::ensure;
use std::fs::File;
use std::fs::OpenOptions;
use std::fs::{self};
use std::io::Write as _;
use std::path::Path;
use std::path::PathBuf;
use std::process::id as process_id;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

pub(crate) const BINARY_NEOFORM_CACHE_DIRECTORY: &str = "local-dependencies-binary-v1";
const CURRENT_POINTER_FILE: &str = "current.json";
const MANIFEST_FILE: &str = "manifest.json";
const CLASSES_FILE: &str = "classes.jar";
const MAX_MANIFEST_BYTES: u64 = 8 * 1024 * 1024;

/// Local disk cache for binary-first `NeoForm` compile JARs (`classes.jar` only,
/// decoupling compilation from lazy source decompilation).
pub(crate) struct BinaryNeoformCache {
    key: LocalDependencyKey,
    slot_dir: PathBuf,
    lock: Option<ArtifactLock>,
    held: Vec<File>,
}

impl BinaryNeoformCache {
    /// Opens and locks the slot directory for `key` under `root`.
    ///
    /// # Errors
    /// Returns an error if reuse is disallowed, directory validation fails, or lock acquisition fails.
    pub(crate) fn begin(
        host: &MinecraftToolchainEnvironment,
        root: &Path,
        key: LocalDependencyKey,
        cancellation: &CancellationToken,
    ) -> Result<Self> {
        cancellation.bail_if_cancelled()?;
        ensure!(
            environment_allows_reuse(host),
            "Binary NeoForm cache declined inherited JVM controls"
        );
        ensure_clean_dir(root)?;
        let slot_dir = root.join(key.directory_name());
        ensure_clean_dir(&slot_dir)?;
        let lock = ArtifactLock::acquire_with_cancellation(
            slot_dir.join("producer.lock"),
            "binary NeoForm compile cache",
            cancellation.clone(),
        )?;
        Ok(Self {
            key,
            slot_dir,
            lock: Some(lock),
            held: Vec::new(),
        })
    }

    /// Looks up a valid cached binary-first `classes.jar`, retaining an OS read-share handle
    /// and releasing the producer lock on hit.
    ///
    /// # Errors
    /// Returns an error only on cancellation; corrupt or stale entries return `Ok(None)`.
    pub(crate) fn lookup(&mut self, cancellation: &CancellationToken) -> Result<Option<PathBuf>> {
        cancellation.bail_if_cancelled()?;
        let pointer_path = self.slot_dir.join(CURRENT_POINTER_FILE);
        let Ok(raw_pointer) = fs::read_to_string(&pointer_path) else {
            return Ok(None);
        };
        let Ok(entry_name) = facet_json::from_str::<String>(&raw_pointer) else {
            return Ok(None);
        };
        if !is_safe_entry_name(&entry_name) {
            return Ok(None);
        }
        let entry_dir = self.slot_dir.join(&entry_name);
        let Ok(entry_meta) = fs::symlink_metadata(&entry_dir) else {
            return Ok(None);
        };
        if is_reparse(&entry_meta) || !entry_meta.is_dir() {
            return Ok(None);
        }
        let manifest_path = entry_dir.join(MANIFEST_FILE);
        let Ok(meta) = fs::symlink_metadata(&manifest_path) else {
            return Ok(None);
        };
        if !meta.is_file() || meta.len() > MAX_MANIFEST_BYTES {
            return Ok(None);
        }
        let Ok(manifest_text) = fs::read_to_string(&manifest_path) else {
            return Ok(None);
        };
        let Ok(manifest) = facet_json::from_str::<BinaryNeoformManifest>(&manifest_text) else {
            return Ok(None);
        };
        if manifest.validate_for_key(&self.key).is_err() {
            return Ok(None);
        }
        let classes_path = entry_dir.join(CLASSES_FILE);
        let Ok(file) = open_shared_read(&classes_path) else {
            return Ok(None);
        };
        let Ok(file_meta) = file.metadata() else {
            return Ok(None);
        };
        if !file_meta.is_file() || file_meta.len() != manifest.classes_bytes {
            return Ok(None);
        }
        self.held.push(file);
        self.release_producer();
        Ok(Some(classes_path))
    }

    /// Atomically publishes freshly produced `classes_bytes`, retains a read-share handle,
    /// releases the producer lock, and returns the durable `classes.jar` path.
    ///
    /// # Errors
    /// Returns an error if writing the JAR, manifest, or atomic pointer fails.
    pub(crate) fn publish(&mut self, classes_bytes: &[u8]) -> Result<PathBuf> {
        let classes_sha256 = sha256(classes_bytes);
        let classes_len = u64::try_from(classes_bytes.len())
            .wrap_err("Binary NeoForm classes.jar length overflow")?;
        let manifest = BinaryNeoformManifest::new(&self.key, classes_len, classes_sha256.clone())?;

        let short_hash = classes_sha256
            .strip_prefix("sha256:")
            .unwrap_or(&classes_sha256);
        let short_prefix = &short_hash[..short_hash.len().min(12)];
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let entry_name = format!("entry-{short_prefix}-{}-{nonce}", process_id());
        let entry_dir = self.slot_dir.join(&entry_name);
        fs::create_dir(&entry_dir)
            .wrap_err_with(|| format!("Failed to create {}", entry_dir.display()))?;

        let classes_path = entry_dir.join(CLASSES_FILE);
        let mut classes_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&classes_path)
            .wrap_err_with(|| format!("Failed to create {}", classes_path.display()))?;
        classes_file.write_all(classes_bytes)?;
        classes_file.flush()?;
        drop(classes_file);

        let manifest_path = entry_dir.join(MANIFEST_FILE);
        let manifest_json = facet_json::to_string(&manifest)?;
        fs::write(&manifest_path, manifest_json.as_bytes())
            .wrap_err_with(|| format!("Failed to write {}", manifest_path.display()))?;

        let pointer_tmp = self.slot_dir.join(format!(
            "{CURRENT_POINTER_FILE}.{}.{nonce}.tmp",
            process_id()
        ));
        let pointer_json = facet_json::to_string(&entry_name)?;
        fs::write(&pointer_tmp, pointer_json.as_bytes())?;
        let pointer_path = self.slot_dir.join(CURRENT_POINTER_FILE);
        replace_file(&pointer_tmp, &pointer_path)?;

        let held_file = open_shared_read(&classes_path)?;
        let held_meta = held_file.metadata()?;
        ensure!(
            held_meta.len() == classes_len,
            "Published binary NeoForm classes.jar length changed immediately after publish"
        );
        self.held.push(held_file);
        cleanup_stale_entries(&self.slot_dir, &entry_name);
        self.release_producer();
        Ok(classes_path)
    }

    pub(crate) fn release_producer(&mut self) {
        let _ = self.lock.take();
    }
}

fn ensure_clean_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path)
        .wrap_err_with(|| format!("Failed to create cache directory {}", path.display()))?;
    let meta = fs::symlink_metadata(path)
        .wrap_err_with(|| format!("Failed to stat cache directory {}", path.display()))?;
    ensure!(
        !is_reparse(&meta),
        "Refusing reparse point for binary NeoForm cache directory {}",
        path.display()
    );
    Ok(())
}

fn is_safe_entry_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.starts_with("entry-")
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn open_shared_read(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        let _ = options.share_mode(1); // FILE_SHARE_READ
    }
    options
        .open(path)
        .wrap_err_with(|| format!("Failed to open held {}", path.display()))
}

fn replace_file(source: &Path, destination: &Path) -> Result<()> {
    if destination.exists() {
        let _ = fs::remove_file(destination);
    }
    fs::rename(source, destination).wrap_err_with(|| {
        format!(
            "Failed to atomically replace {} with {}",
            destination.display(),
            source.display()
        )
    })
}

fn cleanup_stale_entries(slot_dir: &Path, keep_entry: &str) {
    let Ok(entries) = fs::read_dir(slot_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str.starts_with("entry-") && name_str != keep_entry {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}
