//! Explicit integrity checks and retirement of derived Forge dependency entries.

use super::managed_remap_receipt;
use super::project_compilation_cache;
use crate::artifact_lock::ArtifactLock;
use crate::cancellation::CancellationToken;
use crate::jar_build::DependencyCacheKind;
use crate::source_projection::checked_path::checked_directory;
use crate::source_projection::checked_path::is_reparse;
use eyre::Result;
use eyre::ensure;
use std::fs;
use std::io::Read as _;
use std::path::Path;
use std::path::PathBuf;

const MAX_KEYS: usize = 4_096;
const MAX_ENTRIES_PER_KEY: usize = 256;

#[derive(Default, Debug)]
pub struct RemapAuditSummary {
    pub keys: usize,
    pub scratch_roots: usize,
    pub verified: usize,
    pub incomplete: Vec<PathBuf>,
    pub damaged: Vec<(PathBuf, String)>,
}

use crate::jar_build::forge_cache_recipe::valid_store_directory as valid_key;

fn valid_entry(name: &str) -> bool {
    name.starts_with("entry-")
        && name.len() > 6
        && name.len() <= 96
        && name[6..]
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

pub(crate) fn audit_managed_remaps(root: &Path, key: Option<&str>) -> Result<RemapAuditSummary> {
    audit_forge_cache(
        root,
        DependencyCacheKind::Remap,
        key,
        &CancellationToken::new(),
    )
}

fn audit_recipe_keys(
    root: &Path,
    kind: DependencyCacheKind,
    key: Option<&str>,
    cancel: &CancellationToken,
) -> Result<(Vec<String>, usize)> {
    let mut keys = Vec::new();
    let mut scratch_roots = 0;
    if let Some(key) = key {
        ensure!(valid_key(key), "Invalid {kind:?} recipe key");
        keys.push(key.to_owned());
    } else {
        for item in fs::read_dir(root)? {
            cancel.bail_if_cancelled()?;
            let item = item?;
            let name = item.file_name();
            let name = name
                .to_str()
                .ok_or_else(|| eyre::eyre!("Non-UTF8 {kind:?} recipe key"))?;
            let metadata = fs::symlink_metadata(item.path())?;
            ensure!(
                !is_reparse(&metadata),
                "{kind:?} store contains a reparse point"
            );
            if name == "work" {
                ensure!(metadata.is_dir(), "{kind:?} work root is not a directory");
                checked_directory(&item.path())?;
                scratch_roots += 1;
                continue;
            }
            if let Some(key) = name.strip_suffix(".lock") {
                ensure!(
                    valid_key(key) && metadata.is_file(),
                    "Unexpected {kind:?} lock file"
                );
                continue;
            }
            ensure!(
                valid_key(name) && metadata.is_dir(),
                "Unexpected {kind:?} store child: {name}"
            );
            keys.push(name.to_owned());
            ensure!(keys.len() <= MAX_KEYS, "Too many {kind:?} recipe keys");
        }
        keys.sort();
    }
    Ok((keys, scratch_roots))
}

/// # Errors
/// Returns an error if the Forge cache inputs or remap records cannot be inspected.
pub fn audit_forge_cache(
    root: &Path,
    kind: DependencyCacheKind,
    key: Option<&str>,
    cancel: &CancellationToken,
) -> Result<RemapAuditSummary> {
    checked_directory(root)?;
    let (keys, scratch_roots) = audit_recipe_keys(root, kind, key, cancel)?;
    let mut summary = RemapAuditSummary {
        scratch_roots,
        ..RemapAuditSummary::default()
    };
    for key in keys {
        cancel.bail_if_cancelled()?;
        let directory = root.join(&key);
        let _lock = ArtifactLock::acquire_with_cancellation(
            root.join(format!("{key}.lock")),
            format!("audit {kind:?} {key}"),
            cancel.clone(),
        )?;
        checked_directory(&directory)?;
        summary.keys += 1;
        let mut entries = 0;
        for item in fs::read_dir(&directory)? {
            let item = item?;
            entries += 1;
            ensure!(
                entries <= MAX_ENTRIES_PER_KEY,
                "Too many {kind:?} entries in {key}"
            );
            let path = item.path();
            let name = item.file_name();
            let name = name
                .to_str()
                .ok_or_else(|| eyre::eyre!("Non-UTF8 {kind:?} entry"))?;
            ensure!(
                valid_entry(name),
                "Unexpected {kind:?} entry: {}",
                path.display()
            );
            checked_directory(&path)?;
            if !path.join("inputs.sha256").exists() {
                summary.incomplete.push(path);
                continue;
            }
            let fingerprint = if key.starts_with("mc-") {
                let mut marker = String::new();
                project_compilation_cache::open_read(&path.join("inputs.sha256"))?
                    .take(129)
                    .read_to_string(&mut marker)?;
                ensure!(
                    marker
                        .strip_prefix("sha256:")
                        .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())),
                    "Invalid Forge producer marker"
                );
                marker
            } else {
                format!("sha256:{key}")
            };
            let result = match kind {
                DependencyCacheKind::Remap => {
                    managed_remap_receipt::audit_full(&path, &fingerprint, &|| {
                        cancel.bail_if_cancelled()
                    })
                }
                DependencyCacheKind::Neoform => {
                    eyre::bail!("NeoForm entries have a separate receipt format");
                }
                DependencyCacheKind::Forge | DependencyCacheKind::Mcp => {
                    project_compilation_cache::matches(
                        &path,
                        &path.join("inputs.sha256"),
                        &fingerprint,
                        &[("payload", &path.join("payload"))],
                        || cancel.bail_if_cancelled(),
                    )
                }
            };
            match result {
                Ok(true) => summary.verified += 1,
                Ok(false) => summary
                    .damaged
                    .push((path, "output or receipt mismatch".into())),
                Err(error) => summary.damaged.push((path, format!("{error:#}"))),
            }
        }
    }
    Ok(summary)
}

/// Remove one invalidated key atomically under the producer's lock so stale
/// entries do not accumulate in orphaned archive directories.
/// # Errors
/// Returns an error if the selected Forge remap outputs cannot be safely invalidated.
pub fn invalidate_forge_cache(
    root: &Path,
    kind: DependencyCacheKind,
    key: &str,
    cancel: &CancellationToken,
) -> Result<PathBuf> {
    ensure!(
        valid_key(key),
        "Expected a named Forge cache slot or a legacy digest"
    );
    let root = checked_directory(root)?;
    let store = checked_directory(&root.join(kind.store()))?;
    let _lock = ArtifactLock::acquire_with_cancellation(
        store.join(format!("{key}.lock")),
        format!("invalidate {key}"),
        cancel.clone(),
    )?;
    let source = checked_directory(&store.join(key))?;
    cancel.bail_if_cancelled()?;
    fs::remove_dir_all(&source)?;
    Ok(source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doctor_detects_same_size_corruption_and_invalidation_removes_the_entry() -> Result<()> {
        let root = tempfile::tempdir()?;
        let kind = DependencyCacheKind::Mcp;
        let store = root.path().join(kind.store());
        let key = "b".repeat(64);
        let entry = store.join(&key).join("entry-fixture");
        let payload = entry.join("payload");
        let jar = payload.join("renamed.jar");
        fs::create_dir_all(&payload)?;
        fs::write(&jar, b"abcd")?;
        project_compilation_cache::record(
            &entry,
            &entry.join("inputs.sha256"),
            &format!("sha256:{key}"),
            &[("payload", &payload)],
            || Ok(()),
        )?;
        let cancel = CancellationToken::new();
        assert_eq!(
            audit_forge_cache(&store, kind, Some(&key), &cancel)?.verified,
            1
        );
        fs::write(&jar, b"ABCD")?;
        assert_eq!(
            audit_forge_cache(&store, kind, Some(&key), &cancel)?
                .damaged
                .len(),
            1
        );
        drop(invalidate_forge_cache(root.path(), kind, "../escape", &cancel).unwrap_err());
        let removed = invalidate_forge_cache(root.path(), kind, &key, &cancel)?;
        assert_eq!(
            dunce::simplified(&removed),
            dunce::simplified(&store.join(&key))
        );
        assert!(!store.join(&key).exists());
        assert!(
            !fs::read_dir(root.path())?.any(|entry| {
                entry.is_ok_and(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with("invalidated-forge-")
                })
            }),
            "invalidation must not leave orphaned invalidated-forge-* directories"
        );
        Ok(())
    }

    #[test]
    fn full_audit_finds_changed_bytes_and_retains_unsealed_entries() -> Result<()> {
        let root = tempfile::tempdir()?;
        let key = "a".repeat(64);
        let entry = root.path().join(&key).join("entry-fixture");
        let payload = entry.join("payload");
        fs::create_dir_all(&payload)?;
        fs::write(payload.join("specialsource.jar"), b"special")?;
        fs::write(payload.join("remapped.jar"), b"remapped")?;
        project_compilation_cache::record(
            &entry,
            &entry.join("inputs.sha256"),
            &format!("sha256:{key}"),
            &[("payload", &payload)],
            || Ok(()),
        )?;
        fs::create_dir(root.path().join("work"))?;
        let first = audit_managed_remaps(root.path(), None)?;
        assert_eq!(
            (
                first.keys,
                first.verified,
                first.incomplete.len(),
                first.damaged.len(),
                first.scratch_roots
            ),
            (1, 1, 0, 0, 1)
        );
        assert!(!entry.join("managed-remap.sealed").exists());
        assert!(managed_remap_receipt::matches_or_seals(
            &entry,
            &format!("sha256:{key}"),
            &|| Ok(())
        )?);
        fs::write(entry.join("managed-remap.sealed"), b"wrong")?;
        assert_eq!(
            audit_managed_remaps(root.path(), Some(&key))?.damaged.len(),
            1
        );
        fs::remove_file(entry.join("managed-remap.sealed"))?;
        fs::write(payload.join("remapped.jar"), b"REMAPPED")?;
        let second = audit_managed_remaps(root.path(), Some(&key))?;
        assert_eq!((second.verified, second.damaged.len()), (0, 1));
        fs::remove_file(entry.join("inputs.sha256"))?;
        let third = audit_managed_remaps(root.path(), Some(&key))?;
        assert_eq!((third.incomplete.len(), third.damaged.len()), (1, 0));
        fs::create_dir(root.path().join("unexpected"))?;
        drop(audit_managed_remaps(root.path(), None).unwrap_err());
        Ok(())
    }
}
