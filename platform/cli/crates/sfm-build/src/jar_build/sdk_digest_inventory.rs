//! Content digests for the selected JDK files used by `NeoForm` on Windows.

use super::build_snapshot_receipt::ensure_owned_directory;
use super::local_dependency_cache::lease_artifact_ancestors;
use super::local_dependency_cache::open_read;
use super::local_dependency_cache::read_checked;
use crate::artifact_lock::ArtifactLock;
use crate::cancellation::CancellationToken;
use crate::file_identity::file_identity;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use sha2::Digest as _;
use sha2::Sha256;
use std::collections::BTreeMap;
use std::fs::File;
use std::fs::{self};
use std::io::ErrorKind;
use std::io::Read as _;
use std::io::Seek as _;
use std::io::Write as _;
use std::os::windows::fs::MetadataExt as _;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use tempfile::NamedTempFile;

const STORE: &str = "neoform-sdk-digests-v1";
const MAX_INVENTORY: u64 = 8 * 1024 * 1024;

#[derive(Debug, Default, Facet)]
struct SdkFileDigests {
    home: String,
    files: BTreeMap<String, SdkFileDigest>,
}

#[derive(Debug, Facet)]
struct SdkFileDigest {
    identity: String,
    last_write: u64,
    bytes: u64,
    digest: [u8; 32],
}

pub(crate) struct SdkDigestInventory {
    data: SdkFileDigests,
    dirty: bool,
    reused: u64,
    hashed_bytes: u64,
}

#[derive(Default)]
pub(crate) struct SdkDigestInventories {
    entries: Mutex<BTreeMap<PathBuf, Arc<Mutex<Option<SdkDigestInventory>>>>>,
}

impl SdkDigestInventories {
    pub(crate) fn with_inventory<T>(
        &self,
        root: &Path,
        home: &Path,
        major: u32,
        cancel: &CancellationToken,
        observe: impl FnOnce(&mut SdkDigestInventory) -> Result<T>,
    ) -> Result<T> {
        let store = root.join(STORE);
        ensure_owned_directory(root, &store)?;
        let _ancestry = lease_artifact_ancestors(&store)?;
        let file = store.join(format!("jdk-{major}.json"));
        let slot = {
            let mut entries = self
                .entries
                .lock()
                .map_err(|error| eyre::eyre!("JDK inventory registry: {error}"))?;
            Arc::clone(entries.entry(file.clone()).or_default())
        };
        let mut guard = slot
            .lock()
            .map_err(|error| eyre::eyre!("JDK inventory: {error}"))?;
        let _lock = ArtifactLock::acquire_with_cancellation(
            store.join(format!("jdk-{major}.lock")),
            "JDK digest inventory",
            cancel.clone(),
        )?;
        let home = home
            .to_str()
            .ok_or_else(|| eyre::eyre!("Non-Unicode JDK home"))?;
        if guard.is_none() {
            let data = match fs::symlink_metadata(&file) {
                Ok(_) => facet_json::from_slice(&read_checked(&file, MAX_INVENTORY)?.1)?,
                Err(error) if error.kind() == ErrorKind::NotFound => SdkFileDigests::default(),
                Err(error) => return Err(error.into()),
            };
            *guard = Some(SdkDigestInventory {
                data,
                dirty: false,
                reused: 0,
                hashed_bytes: 0,
            });
        }
        let inventory = guard
            .as_mut()
            .ok_or_else(|| eyre::eyre!("JDK inventory was not loaded"))?;
        if inventory.data.home != home {
            inventory.data = SdkFileDigests {
                home: home.to_owned(),
                files: BTreeMap::new(),
            };
            inventory.dirty = true;
        }
        let previous = (inventory.reused, inventory.hashed_bytes);
        let result = observe(inventory)?;
        tracing::info!(
            jdk_major = major,
            reused_files = inventory.reused - previous.0,
            hashed_bytes = inventory.hashed_bytes - previous.1,
            "neoform_sdk_digest_inventory"
        );
        if inventory.dirty {
            let bytes = facet_json::to_string(&inventory.data)?;
            ensure!(
                bytes.len() as u64 <= MAX_INVENTORY,
                "JDK digest inventory exceeds its bound"
            );
            let mut pending = NamedTempFile::new_in(store)?;
            pending.write_all(bytes.as_bytes())?;
            pending.as_file().sync_all()?;
            pending.persist(file)?;
            inventory.dirty = false;
        }
        Ok(result)
    }
}

impl SdkDigestInventory {
    pub(crate) fn digest(
        &mut self,
        path: &Path,
        file: &mut File,
        bytes: u64,
        cancel: &CancellationToken,
    ) -> Result<[u8; 32]> {
        cancel.bail_if_cancelled()?;
        let relative = path
            .strip_prefix(&self.data.home)?
            .to_str()
            .ok_or_else(|| eyre::eyre!("Non-Unicode JDK input"))?;
        let identity = file_identity(file)?.encoded();
        let metadata = file.metadata()?;
        ensure!(metadata.len() == bytes, "JDK input size changed");
        let last_write = metadata.last_write_time();
        if let Some(previous) = self.data.files.get(relative)
            && previous.identity == identity
            && previous.bytes == bytes
            && previous.last_write == last_write
        {
            self.reused += 1;
            return Ok(previous.digest);
        }
        let digest = read_sdk_digest(file, bytes, cancel)?;
        self.hashed_bytes += bytes;
        self.data.files.insert(
            relative.to_owned(),
            SdkFileDigest {
                identity,
                last_write,
                bytes,
                digest,
            },
        );
        self.dirty = true;
        Ok(digest)
    }
}

pub(crate) fn read_sdk_digest(
    file: &mut File,
    bytes: u64,
    cancel: &CancellationToken,
) -> Result<[u8; 32]> {
    ensure!(bytes <= 1024 * 1024 * 1024, "Oversized JDK input");
    file.rewind()?;
    let mut digest = Sha256::new();
    let mut n = 0u64;
    let mut buffer = vec![0; 64 * 1024];
    loop {
        cancel.bail_if_cancelled()?;
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        n += u64::try_from(count)?;
        ensure!(n <= bytes, "JDK input grew while hashing");
        digest.update(&buffer[..count]);
    }
    ensure!(n == bytes, "JDK input length changed while hashing");
    Ok(digest.finalize().into())
}

/// Verify the published SDK digest inventories without updating them.
pub(super) fn doctor_sdk_inventories(common: &Path, cancel: &CancellationToken) -> Result<()> {
    let store = common.join(STORE);
    match fs::symlink_metadata(&store) {
        Ok(_) => (),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    }
    let _store = lease_artifact_ancestors(&store)?;
    for child in fs::read_dir(&store)? {
        let child = child?;
        let path = child.path();
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|n| n.to_str())
            .ok_or_else(|| eyre::eyre!("Invalid SDK inventory filename"))?;
        let major: u32 = stem
            .strip_prefix("jdk-")
            .ok_or_else(|| eyre::eyre!("Invalid SDK inventory name"))?
            .parse()?;
        ensure!(stem == format!("jdk-{major}"), "Invalid SDK inventory name");
        let _lock = ArtifactLock::acquire_with_cancellation(
            store.join(format!("jdk-{major}.lock")),
            "JDK digest inventory",
            cancel.clone(),
        )?;
        let data: SdkFileDigests = facet_json::from_slice(&read_checked(&path, MAX_INVENTORY)?.1)?;
        let home = Path::new(&data.home);
        ensure!(home.is_absolute(), "JDK inventory lacks an absolute home");
        for (relative, record) in data.files {
            let relative = Path::new(&relative);
            ensure!(
                relative
                    .components()
                    .all(|part| matches!(part, Component::Normal(_)))
                    && (relative == Path::new("release")
                        || ["bin", "lib", "conf"]
                            .iter()
                            .any(|name| relative.starts_with(name))),
                "Invalid relative JDK path"
            );
            let path = home.join(relative);
            let _ancestors = lease_artifact_ancestors(
                path.parent()
                    .ok_or_else(|| eyre::eyre!("JDK input lacks parent"))?,
            )?;
            let mut file = open_read(&path)?;
            ensure!(
                file.metadata()?.len() == record.bytes
                    && read_sdk_digest(&mut file, record.bytes, cancel)? == record.digest,
                "JDK inventory digest mismatch for {}",
                path.display()
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_sdk_digests_keep_identity_and_doctor_detects_same_stamp_changes() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let home = fixture.path().join("jdk");
        fs::create_dir(&home)?;
        let path = home.join("release");
        fs::write(&path, b"first")?;
        let cancel = CancellationToken::new();
        let observe = |fresh: bool| -> Result<[u8; 32]> {
            let session = SdkDigestInventories::default();
            session.with_inventory(fixture.path(), &home, 21, &cancel, |inventory| {
                let mut handle = open_read(&path)?;
                let digest = inventory.digest(&path, &mut handle, 5, &cancel)?;
                assert_eq!(inventory.hashed_bytes, if fresh { 5 } else { 0 });
                Ok(digest)
            })
        };
        let original = observe(true)?;
        assert_eq!(observe(false)?, original);
        doctor_sdk_inventories(fixture.path(), &cancel)?;
        let modified = fs::metadata(&path)?.modified()?;
        let mut handle = File::options().write(true).open(&path)?;
        handle.write_all(b"other")?;
        handle.set_modified(modified)?;
        drop(handle);
        assert_eq!(observe(false)?, original);
        assert!(doctor_sdk_inventories(fixture.path(), &cancel).is_err());
        let replacement = home.join("new-release");
        fs::write(&replacement, b"other")?;
        fs::remove_file(&path)?;
        fs::rename(replacement, &path)?;
        assert_ne!(observe(true)?, original);
        doctor_sdk_inventories(fixture.path(), &cancel)?;
        Ok(())
    }
}
