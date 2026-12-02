use super::project_plan::create_plan_for_project;
use crate::branch_targets::WorktreeTarget;
use crate::branch_targets::select_required_worktree_targets;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildOptions;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::BuildProjectIdentity;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::NativePlanningOptions;
use eyre::Result;

pub(in crate::jar_build::engine) fn resolve_build_targets(
    options: &BuildOptions,
) -> Result<Vec<WorktreeTarget>> {
    select_required_worktree_targets(options.worktree_query()?, &options.app_home)
}

#[tracing::instrument(
    target = ENGINE_TRACE_TARGET,
    level = "info",
    skip_all,
    fields(
        selection = ?options.selection,
        target = %target.branch,
        refresh = options.refresh,
        allow_local_artifact_cache = options.allow_local_artifact_cache,
        require_portable_artifacts = options.require_portable_artifacts,
    )
)]
pub(in crate::jar_build::engine) fn create_plan_for_target(
    options: &BuildOptions,
    target: &WorktreeTarget,
    cancellation_token: &CancellationToken,
) -> Result<BuildPlan> {
    eyre::ensure!(
        options.cache_root.is_none(),
        "--cache-root requires a catalog projection, not a branch worktree"
    );
    let identity = BuildProjectIdentity::Worktree {
        branch: target.branch.clone(),
        root: target.worktree_path.as_path().to_path_buf(),
    };
    create_plan_for_project(
        &NativePlanningOptions::from(options),
        &identity,
        cancellation_token,
    )
}
