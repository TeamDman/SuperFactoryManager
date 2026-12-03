use super::project_plan::create_plan_for_project;
use crate::branch_targets::WorktreeTarget;
use crate::branch_targets::select_required_worktree_targets;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildMode;
use crate::jar_build::BuildSelection;
use crate::jar_build::InvocationContext;
use crate::jar_build::ProjectBuildRequest;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::BuildProjectIdentity;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::NativePlanningOptions;
use crate::paths::AppHome;
use eyre::Result;

pub(in crate::jar_build::engine) fn resolve_build_targets(
    selection: &BuildSelection,
    app_home: &AppHome,
) -> Result<Vec<WorktreeTarget>> {
    select_required_worktree_targets(selection.worktree_query()?, app_home)
}

#[tracing::instrument(
    target = ENGINE_TRACE_TARGET,
    level = "info",
    skip_all,
    fields(
        selection = ?options.targets.selection,
        target = %target.branch,
        refresh = options.build.cache.refresh,
        allow_local_artifact_cache = options.build.artifacts.allow_local_artifact_cache,
        require_portable_artifacts = options.build.artifacts.require_portable_artifacts,
    )
)]
pub(in crate::jar_build::engine) fn create_plan_for_target(
    options: &ProjectBuildRequest,
    invocation: &InvocationContext,
    mode: BuildMode,
    target: &WorktreeTarget,
    cancellation_token: &CancellationToken,
) -> Result<BuildPlan> {
    eyre::ensure!(
        options.build.cache.root.is_none(),
        "--cache-root requires a catalog projection, not a branch worktree"
    );
    let identity = BuildProjectIdentity::Worktree {
        branch: target.branch.clone(),
        root: target.worktree_path.as_path().to_path_buf(),
    };
    create_plan_for_project(
        &NativePlanningOptions::new(invocation, &options.build, mode),
        &identity,
        cancellation_token,
    )
}
