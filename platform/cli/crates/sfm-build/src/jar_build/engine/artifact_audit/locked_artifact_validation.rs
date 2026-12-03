use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::WeakArtifactValidation;
use eyre::Context;
use sfm_core::hash::ContentHash;
use sfm_lockfile::ArtifactLockEntry;
use std::fs;
use std::io::Cursor;
use std::io::Read;
use std::path::Path;
use zip::ZipArchive;

pub(in crate::jar_build::engine) fn validate_locked_artifact_content(
    path: &Path,
    locked: &ArtifactLockEntry,
    actual_hash: ContentHash,
) -> eyre::Result<()> {
    if actual_hash == locked.hash {
        return Ok(());
    }
    if let Some(weak) = locked.weak.as_ref() {
        validate_weak_mod_metadata(path, weak)?;
        tracing::warn!(target: ENGINE_TRACE_TARGET,
            artifact = %path.display(),
            actual_hash = %actual_hash,
            locked_hash = %locked.hash,
            mod_id = weak.mod_id,
            version = weak.version,
            "weak artifact hash mismatch accepted after mod metadata validation"
        );
        return Ok(());
    }

    eyre::bail!(
        "Artifact {} resolved with content hash {}, but sfm-toolchain.lock.json requires {}",
        locked.coordinate.as_deref().unwrap_or("<unknown>"),
        actual_hash,
        locked.hash
    );
}

pub(in crate::jar_build::engine) fn validate_weak_mod_metadata(
    path: &Path,
    weak: &WeakArtifactValidation,
) -> eyre::Result<()> {
    let metadata = read_zip_text_entry(path, &weak.metadata_path)?;
    let actual_mod_id = metadata_assignment(&metadata, "modId")
        .ok_or_else(|| eyre::eyre!("{} has no modId assignment", weak.metadata_path.display()))?;
    let actual_version = metadata_assignment(&metadata, "version")
        .ok_or_else(|| eyre::eyre!("{} has no version assignment", weak.metadata_path.display()))?;

    if actual_mod_id != weak.mod_id || actual_version != weak.version {
        eyre::bail!(
            "Weak artifact {} metadata mismatch in {}: expected modId={} version={}, found modId={} version={}",
            path.display(),
            weak.metadata_path.display(),
            weak.mod_id,
            weak.version,
            actual_mod_id,
            actual_version
        );
    }
    Ok(())
}

fn read_zip_text_entry(path: &Path, entry_name: &Path) -> eyre::Result<String> {
    let entry_name = entry_name.to_string_lossy().replace('\\', "/");
    let bytes = fs::read(path).wrap_err_with(|| format!("Failed to read {}", path.display()))?;
    let cursor = Cursor::new(bytes);
    let mut archive = ZipArchive::new(cursor)
        .wrap_err_with(|| format!("Failed to read zip archive {}", path.display()))?;
    let mut entry = archive
        .by_name(&entry_name)
        .wrap_err_with(|| format!("Archive {} missing {entry_name}", path.display()))?;
    let mut content = String::new();
    entry
        .read_to_string(&mut content)
        .wrap_err_with(|| format!("Failed to read {entry_name} from {}", path.display()))?;
    Ok(content)
}

fn metadata_assignment(content: &str, key: &str) -> Option<String> {
    content.lines().find_map(|line| {
        let line = line.split('#').next()?.trim();
        let (left, right) = line.split_once('=')?;
        if left.trim() != key {
            return None;
        }
        Some(
            right
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_string(),
        )
    })
}
