use crate::artifact_lock::ArtifactLock;
use crate::jar_build::BuildOptions;
use crate::jar_build::engine::model::BuildPlan;
use std::path::PathBuf;

pub(in crate::jar_build::engine) fn acquire_build_cache_lock(
    options: &BuildOptions,
    plan: &BuildPlan,
    operation: &str,
) -> eyre::Result<ArtifactLock> {
    let lock_path = build_cache_lock_path(plan);
    let artifact = format!("{} build cache for {operation}", plan.target_label());
    if options.wait_for_build_lock {
        return ArtifactLock::acquire(&lock_path, artifact);
    }
    ArtifactLock::try_acquire(&lock_path, artifact)?.ok_or_else(|| {
        eyre::eyre!(
            "SFM build cache for branch {} is already locked by another sfm process.\n\
             Worktree: {}\n\
             Cache: {}\n\
             Lock: {}\n\
             Another compile/check is preparing mutable outputs for this cache.\n\
             Live games own separate snapshots and runtime slots; rerun with `--wait-for-build-lock` to wait for the producer.",
            plan.target_label(),
            plan.repository_root().display(),
            plan.cache_dir.display(),
            lock_path.display()
        )
    })
}

pub(in crate::jar_build::engine) fn build_cache_lock_path(plan: &BuildPlan) -> PathBuf {
    plan.cache_dir.join(".locks").join("build-cache.lock")
}
