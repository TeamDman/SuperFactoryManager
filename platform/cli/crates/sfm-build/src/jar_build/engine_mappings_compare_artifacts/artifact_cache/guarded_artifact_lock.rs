use super::artifact_paths::artifact_lock_path;
use crate::artifact_lock::ArtifactLock;
use crate::cancellation::CancellationToken;
use crate::jar_build::engine::native_cache_root;
use std::fs::File;
use std::path::Path;

#[cfg(test)]
pub(super) fn acquire_artifact_path_lock(path: &Path) -> eyre::Result<ArtifactLock> {
    ArtifactLock::acquire(artifact_lock_path(path)?, path.display().to_string())
}

pub(in crate::jar_build::engine) fn acquire_artifact_path_lock_cancellable(
    cache_owner: Option<&native_cache_root::NativeCacheRoot>,
    path: &Path,
    cancellation_token: &CancellationToken,
) -> eyre::Result<GuardedArtifactLock> {
    let ancestry = native_cache_root::NativeCacheRoot::guard_artifact_parent_if_owned(
        cache_owner,
        path,
        cancellation_token,
    )?;
    let lock = ArtifactLock::acquire_with_cancellation(
        artifact_lock_path(path)?,
        path.display().to_string(),
        cancellation_token.clone(),
    )?;
    Ok(GuardedArtifactLock {
        _lock: lock,
        _ancestry: ancestry,
    })
}

#[derive(Debug)]
pub(in crate::jar_build::engine) struct GuardedArtifactLock {
    // Drop the artifact lock before releasing its directory handles.
    _lock: ArtifactLock,
    _ancestry: Vec<File>,
}
