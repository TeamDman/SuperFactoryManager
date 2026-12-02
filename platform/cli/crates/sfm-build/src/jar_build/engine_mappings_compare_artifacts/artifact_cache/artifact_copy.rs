use super::artifact_paths::replace_artifact_file;
use super::artifact_paths::write_unique_temp_file;
use super::artifact_reuse::existing_file_matches_hash;
use super::artifact_reuse::prepare_existing_artifact_for_reuse;
use super::artifact_reuse::remove_bad_artifacts_for;
#[cfg(test)]
use super::guarded_artifact_lock::acquire_artifact_path_lock;
use crate::jar_build::hash::ContentHash;
use eyre::Context as _;
use std::fs;
use std::path::Path;

#[cfg(test)]
pub(in crate::jar_build::engine) fn copy_file_to_path_checked(
    source: &Path,
    path: &Path,
    expected_hash: Option<&ContentHash>,
) -> eyre::Result<()> {
    let _lock = acquire_artifact_path_lock(path)?;
    copy_file_to_path_checked_locked(source, path, expected_hash)
}

pub(in crate::jar_build::engine) fn copy_file_to_path_checked_locked(
    source: &Path,
    path: &Path,
    expected_hash: Option<&ContentHash>,
) -> eyre::Result<()> {
    prepare_existing_artifact_for_reuse(path, expected_hash)?;
    if path.is_file()
        && expected_hash
            .is_some_and(|expected| existing_file_matches_hash(path, expected).unwrap_or(false))
    {
        return Ok(());
    }

    let bytes =
        fs::read(source).wrap_err_with(|| format!("Failed to read {}", source.display()))?;
    let temporary_path = write_unique_temp_file(path, &bytes)?;
    if let Some(expected_hash) = expected_hash {
        let actual_hash = ContentHash::from_path(&temporary_path, expected_hash.algorithm)?;
        if actual_hash != *expected_hash {
            let _ = fs::remove_file(&temporary_path);
            eyre::bail!(
                "Copied local artifact {} with content hash {}, expected {}",
                source.display(),
                actual_hash,
                expected_hash
            );
        }
    }
    replace_artifact_file(&temporary_path, path)?;
    remove_bad_artifacts_for(path)?;
    Ok(())
}
