#[cfg(windows)]
use super::local_dependency_cache::lease_ancestors;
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

pub(crate) fn doctor_neoform_cache(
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

pub(crate) fn invalidate_neoform_cache(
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
    key.len() == 64
        && key
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

fn validate_key(key: &str) -> Result<()> {
    ensure!(
        valid_key(key),
        "Expected a 64-character lowercase NeoForm cache key"
    );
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
    lease_ancestors(root)
}
#[cfg(target_os = "linux")]
fn hold_store(root: &Path) -> Result<Directory> {
    let store = Directory::open(root)?;
    store.require_owner()?;
    Ok(store)
}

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

    fn inspect(&self, key: &str, cancel: &CancellationToken) -> Result<bool> {
        if !exists(&self.pointer_path())? {
            return Ok(false);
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
        manifest.validate_stored_key(key)?;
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
        verify_payloads(&entry, &manifest, cancel)?;
        Ok(true)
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
