use super::artifact_paths::artifact_file_name;
use super::artifact_paths::unique_sibling_path;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::hash::ContentHash;
use eyre::Context as _;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use tracing::instrument;
use tracing::warn;

pub(in crate::jar_build::engine) fn prepare_existing_artifact_for_reuse(
    path: &Path,
    expected_hash: Option<&ContentHash>,
) -> eyre::Result<()> {
    let Some(expected_hash) = expected_hash else {
        return Ok(());
    };
    if !path.is_file() {
        return Ok(());
    }
    let actual_hash = ContentHash::from_path(path, expected_hash.algorithm)?;
    if actual_hash == *expected_hash {
        return Ok(());
    }
    quarantine_bad_artifact(path, &actual_hash, expected_hash)
}

#[instrument(target = ENGINE_TRACE_TARGET, level = "debug", skip_all)]
pub(in crate::jar_build::engine) fn existing_file_matches_hash(
    path: &Path,
    expected_hash: &ContentHash,
) -> eyre::Result<bool> {
    Ok(path.is_file() && ContentHash::from_path(path, expected_hash.algorithm)? == *expected_hash)
}

fn quarantine_bad_artifact(
    path: &Path,
    actual_hash: &ContentHash,
    expected_hash: &ContentHash,
) -> eyre::Result<()> {
    let bad_path = unique_sibling_path(path, &format!("bad.{}", actual_hash.hex()))?;
    warn!(target: ENGINE_TRACE_TARGET,
        path = %path.display(),
        bad_path = %bad_path.display(),
        actual_hash = %actual_hash,
        expected_hash = %expected_hash,
        "quarantining corrupt artifact"
    );
    fs::rename(path, &bad_path).wrap_err_with(|| {
        format!(
            "Failed to quarantine corrupt artifact {} as {}",
            path.display(),
            bad_path.display()
        )
    })
}

pub(super) fn remove_bad_artifacts_for(path: &Path) -> eyre::Result<()> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    if !parent.is_dir() {
        return Ok(());
    }
    let file_name = artifact_file_name(path)?;
    let bad_prefix = format!("{file_name}.bad.");
    for entry in
        fs::read_dir(parent).wrap_err_with(|| format!("Failed to read {}", parent.display()))?
    {
        let entry = entry?;
        let entry_path = entry.path();
        let is_bad_artifact = entry_path
            .file_name()
            .and_then(OsStr::to_str)
            .is_some_and(|name| name.starts_with(&bad_prefix));
        if is_bad_artifact {
            fs::remove_file(&entry_path)
                .wrap_err_with(|| format!("Failed to remove {}", entry_path.display()))?;
        }
    }
    Ok(())
}
