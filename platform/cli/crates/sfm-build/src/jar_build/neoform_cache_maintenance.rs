#[cfg(windows)]
use super::local_dependency_cache::lease_ancestors;
#[cfg(windows)]
use super::local_dependency_cache::lease_artifact_ancestors;
#[cfg(target_os = "linux")]
use super::local_dependency_cache::linux::verify_payloads;
#[cfg(target_os = "linux")]
use super::local_dependency_cache::linux_io::Directory;
#[cfg(target_os = "linux")]
use super::local_dependency_cache::linux_io::HeldFile;
#[cfg(target_os = "linux")]
use super::local_dependency_cache::linux_io::Lease;
#[cfg(target_os = "linux")]
use super::local_dependency_cache::linux_io::readonly_owned;
#[cfg(windows)]
use super::local_dependency_cache::lock_key;
#[cfg(windows)]
use super::local_dependency_cache::open_read;
#[cfg(windows)]
use super::local_dependency_cache::read_checked;
use super::local_dependency_cache::valid_entry;
#[cfg(windows)]
use super::local_dependency_cache::verify_file;
use super::local_dependency_key::LocalDependencyKey;
use super::local_dependency_manifest::LocalDependencyManifest;
#[cfg(windows)]
use crate::artifact_lock::ArtifactLock;
use crate::cancellation::CancellationToken;
use eyre::Result;
use eyre::WrapErr as _;
use eyre::ensure;
use std::fs;
#[cfg(windows)]
use std::fs::File;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

#[cfg(windows)]
pub(super) const NEOFORM_CACHE_DIRECTORY: &str = "local-dependencies-v1";
#[cfg(target_os = "linux")]
pub(super) const NEOFORM_CACHE_DIRECTORY: &str = "local-dependencies-linux-v1";

/// # Errors
/// Returns an error if the selected `NeoForm` cache cannot be inspected.
pub fn doctor_neoform_cache(
    common_cache: &Path,
    key: Option<&str>,
    cancel: &CancellationToken,
) -> Result<Vec<String>> {
    #[cfg(windows)]
    if key.is_none() {
        super::sdk_digest_inventory::doctor_sdk_inventories(common_cache, cancel)?;
    }
    let root = common_cache.join(NEOFORM_CACHE_DIRECTORY);
    let keys = if let Some(key) = key {
        validate_key(key)?;
        vec![key.to_owned()]
    } else {
        let mut keys = Vec::new();
        let _root = hold_store(&root)?;
        for child in fs::read_dir(&root)? {
            cancel.bail_if_cancelled()?;
            let child = child?;
            let name = child.file_name();
            if let Some(key) = name.to_str().filter(|key| valid_key(key)) {
                keys.push(key.to_owned());
            }
        }
        keys.sort_unstable();
        keys
    };
    let mut verified = Vec::new();
    for key in keys {
        cancel.bail_if_cancelled()?;
        let result = KeyLease::acquire(&root, &key, cancel)
            .and_then(|lease| lease.inspect(&key, cancel))
            .wrap_err_with(|| format!("Checking NeoForm cache key {key}"))?;
        if result {
            verified.push(key);
        }
    }
    Ok(verified)
}

/// # Errors
/// Returns an error if the selected `NeoForm` cache entries cannot be safely invalidated.
pub fn invalidate_neoform_cache(
    common_cache: &Path,
    key: &str,
    cancel: &CancellationToken,
) -> Result<bool> {
    validate_key(key)?;
    cancel.bail_if_cancelled()?;
    let root = common_cache.join(NEOFORM_CACHE_DIRECTORY);
    if !exists(&root.join(key))? {
        return Ok(false);
    }
    let lease = KeyLease::acquire(&root, key, cancel)?;
    // Validate the file itself without following or trusting its contents. A torn
    // pointer can be invalidated just like a healthy one.
    #[cfg(windows)]
    {
        let path = lease.pointer_path();
        if !exists(&path)? {
            return Ok(false);
        }
        drop(open_read(&path)?);
        cancel.bail_if_cancelled()?;
        fs::remove_file(path)?;
        Ok(true)
    }
    #[cfg(target_os = "linux")]
    {
        lease.directory.detach_file("current.json")
    }
}

fn valid_key(key: &str) -> bool {
    legacy_key(key)
        || (key.starts_with("neoform-")
            && key.len() <= 200
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".@_+-".contains(&b))
            && !key.ends_with('.'))
}

pub(super) fn previous_generation(slot: &str, directory: &str) -> bool {
    directory
        .strip_prefix(slot)
        .and_then(|suffix| suffix.strip_prefix("-generation-"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

pub(super) fn earlier_generation_names(directory: &Path, slot: &str) -> Result<Vec<String>> {
    let root = directory
        .parent()
        .ok_or_else(|| eyre::eyre!("Missing NeoForm store root"))?;
    let mut names = Vec::new();
    for item in fs::read_dir(root)? {
        let item = item?;
        if let Some(name) = item
            .file_name()
            .to_str()
            .filter(|name| previous_generation(slot, name))
        {
            ensure!(
                item.file_type()?.is_dir(),
                "Non-directory NeoForm generation"
            );
            names.push(name.to_owned());
        }
    }
    names.sort_unstable();
    Ok(names)
}

/// # Errors
/// Returns an error if an entry cannot be read, verified, or migrated.
pub fn migrate_neoform_cache(
    common: &Path,
    cancel: &CancellationToken,
) -> Result<Vec<(String, String)>> {
    let root = common.join(NEOFORM_CACHE_DIRECTORY);
    let _root_guard = hold_store(&root)?;
    let mut old = Vec::new();
    for item in fs::read_dir(&root)? {
        cancel.bail_if_cancelled()?;
        let item = item?;
        let name = item.file_name();
        if let Some(name) = name.to_str().filter(|name| legacy_key(name)) {
            ensure!(
                item.file_type()?.is_dir(),
                "Historical NeoForm key is not a directory"
            );
            let pointer = item.path().join("current.json");
            if exists(&pointer)? {
                old.push((fs::symlink_metadata(pointer)?.modified()?, name.to_owned()));
            }
        }
    }
    old.sort_unstable_by(|a, b| b.cmp(a));
    let mut result = Vec::new();
    for (_, old_key) in old {
        cancel.bail_if_cancelled()?;
        let lease = KeyLease::acquire(&root, &old_key, cancel)?;
        let Some(slot) = lease.with_manifest(cancel, |_, manifest| {
            manifest.migration_destination(&old_key)
        })?
        else {
            continue;
        };
        validate_key(&slot)?;
        #[cfg(windows)]
        drop(lease);
        let mut generation = 0u32;
        loop {
            let name = if generation == 0 {
                slot.clone()
            } else {
                format!("{slot}-generation-{generation}")
            };
            let destination = root.join(&name);
            if !exists(&destination)? {
                match fs::rename(root.join(&old_key), &destination) {
                    Ok(()) => {
                        tracing::info!(
                            old = old_key,
                            new = name,
                            "Migrated NeoForm dependency cache"
                        );
                        result.push((old_key, name));
                        break;
                    }
                    Err(_) if exists(&destination)? => (),
                    Err(error) => {
                        return Err(error).wrap_err_with(|| {
                            format!("Moving NeoForm generation {old_key} to {name}")
                        });
                    }
                }
            }
            generation = generation
                .checked_add(1)
                .ok_or_else(|| eyre::eyre!("Too many NeoForm generations"))?;
        }
    }
    Ok(result)
}

fn legacy_key(key: &str) -> bool {
    key.len() == 64
        && key
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

fn validate_key(key: &str) -> Result<()> {
    ensure!(
        valid_key(key),
        "Expected a named NeoForm recipe or legacy digest"
    );
    Ok(())
}

/// Adopt one compatible pre-cutover entry without copying or regenerating its JARs.
/// Once a named directory exists, invalidation of its head cannot resurrect an old entry.
pub(super) fn migrate_matching_entry(
    root: &Path,
    key: &LocalDependencyKey,
    cancel: &CancellationToken,
) -> Result<()> {
    let directory_name = key.directory_name();
    validate_key(&directory_name)?;
    let destination = root.join(&directory_name);
    if exists(&destination)? {
        return Ok(());
    }
    let _root = hold_store(root)?;
    for child in fs::read_dir(root)? {
        cancel.bail_if_cancelled()?;
        let child = child?;
        let name = child.file_name();
        let Some(name) = name.to_str().filter(|name| legacy_key(name)) else {
            continue;
        };
        if !child.file_type()?.is_dir() {
            continue;
        }
        let lease = match KeyLease::acquire(root, name, cancel) {
            Ok(lease) => lease,
            Err(_) if exists(&destination)? || !exists(&child.path())? => continue,
            Err(error) => return Err(error),
        };
        let candidate = lease.with_manifest(cancel, |_, manifest| {
            manifest.matches_inputs(name, Some(key))
        });
        if !matches!(candidate, Ok(Some(true))) {
            continue;
        }
        // Windows denies renaming an active directory while its handles are held.
        #[cfg(windows)]
        drop(lease);
        match fs::rename(root.join(name), &destination) {
            Ok(()) => tracing::info!(
                old = name,
                new = directory_name,
                "Migrated NeoForm dependency cache"
            ),
            Err(_) if exists(&destination)? => (),
            Err(error) => {
                return Err(error).wrap_err("Migrating a previous NeoForm cache directory");
            }
        }
        break;
    }
    Ok(())
}

fn exists(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

#[cfg(windows)]
fn hold_store(root: &Path) -> Result<Vec<File>> {
    lease_artifact_ancestors(root)
}
#[cfg(target_os = "linux")]
fn hold_store(root: &Path) -> Result<Directory> {
    let store = Directory::open(root)?;
    store.require_owner()?;
    Ok(store)
}

#[cfg(windows)]
type MaintenanceEntry = PathBuf;
#[cfg(target_os = "linux")]
type MaintenanceEntry = Directory;

struct KeyLease {
    #[cfg(windows)]
    directory: PathBuf,
    #[cfg(windows)]
    _producer: ArtifactLock,
    #[cfg(windows)]
    _ancestors: Vec<File>,
    #[cfg(target_os = "linux")]
    directory: Directory,
    #[cfg(target_os = "linux")]
    _producer: Lease,
}

impl KeyLease {
    #[cfg(windows)]
    fn acquire(root: &Path, key: &str, cancel: &CancellationToken) -> Result<Self> {
        let directory = root.join(key);
        let ancestors = lease_ancestors(&directory)?;
        let producer = lock_key(&directory, cancel)?;
        Ok(Self {
            directory,
            _producer: producer,
            _ancestors: ancestors,
        })
    }
    #[cfg(target_os = "linux")]
    fn acquire(root: &Path, key: &str, cancel: &CancellationToken) -> Result<Self> {
        let store = hold_store(root)?;
        let directory = store.child(key, false)?;
        directory.require_owner()?;
        let producer = directory.lock("producer.lock", cancel)?;
        Ok(Self {
            directory,
            _producer: producer,
        })
    }

    fn pointer_path(&self) -> PathBuf {
        #[cfg(windows)]
        {
            self.directory.join("current.json")
        }
        #[cfg(target_os = "linux")]
        {
            self.directory.access("current.json")
        }
    }

    fn with_manifest<T>(
        &self,
        cancel: &CancellationToken,
        inspect: impl FnOnce(&MaintenanceEntry, &LocalDependencyManifest) -> Result<T>,
    ) -> Result<Option<T>> {
        cancel.bail_if_cancelled()?;
        if !exists(&self.pointer_path())? {
            return Ok(None);
        }
        #[cfg(windows)]
        let raw = read_checked(&self.pointer_path(), 4096)?.1;
        #[cfg(target_os = "linux")]
        let raw = read_metadata(&self.directory, "current.json", 4096, cancel)?;
        let name: String = facet_json::from_slice(&raw)?;
        ensure!(valid_entry(&name), "Unsafe NeoForm entry name");
        #[cfg(windows)]
        let (entry, _ancestors, raw) = {
            let entry = self.directory.join(name);
            let ancestors = lease_ancestors(&entry)?;
            let (_, raw) = read_checked(&entry.join("manifest.json"), 8 * 1024 * 1024)?;
            (entry, ancestors, raw)
        };
        #[cfg(target_os = "linux")]
        let (entry, raw) = {
            let entry = self.directory.child(&name, false)?;
            entry.require_owner()?;
            let raw = read_metadata(&entry, "manifest.json", 8 * 1024 * 1024, cancel)?;
            (entry, raw)
        };
        let manifest: LocalDependencyManifest = facet_json::from_slice(&raw)?;
        ensure!(
            raw == facet_json::to_string(&manifest)?.as_bytes(),
            "Noncanonical dependency manifest"
        );
        Ok(Some(inspect(&entry, &manifest)?))
    }

    fn inspect(&self, key: &str, cancel: &CancellationToken) -> Result<bool> {
        let checked = self.with_manifest(cancel, |entry, manifest| {
            manifest.matches_inputs(key, None)?;
            #[cfg(windows)]
            for (name, bytes, digest) in [
                (
                    "classes.jar",
                    manifest.classes_bytes,
                    &manifest.classes_sha256,
                ),
                (
                    "sources.jar",
                    manifest.sources_bytes,
                    &manifest.sources_sha256,
                ),
            ] {
                verify_file(&entry.join(name), bytes, digest, cancel, true)
                    .wrap_err_with(|| format!("Checking {name}"))?;
            }
            #[cfg(target_os = "linux")]
            verify_payloads(entry, manifest, cancel)?;
            Ok(())
        })?;
        Ok(checked.is_some())
    }
}

#[cfg(target_os = "linux")]
fn read_metadata(
    directory: &Directory,
    name: &str,
    bound: u64,
    cancel: &CancellationToken,
) -> Result<Vec<u8>> {
    let held = HeldFile::capture(directory, name, bound, cancel)?;
    readonly_owned(&held.file)?;
    held.content(cancel)
}
