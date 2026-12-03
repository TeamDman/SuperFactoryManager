use super::build_target_execution::execute_build_target;
use super::execute_targets::execute_targets;
use super::run_target_execution::execute_run_target;
use super::run_test_target_execution::execute_run_test_target;
use super::target_execution_summary::TargetExecutionSummary;
use crate::branch_targets::WorktreeTarget;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildMode;
use crate::jar_build::InvocationContext;
use crate::jar_build::ProjectBuildRequest;
use crate::jar_build::RunAction;
use crate::jar_build::RunRequest;
use crate::jar_build::RunTestOptions;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::projection::execute_source_output_target;
use crate::jar_build::engine::projection::validate_static_puppet_selection_for_target;

pub(in crate::jar_build::engine) fn execute_build_targets(
    options: &ProjectBuildRequest,
    invocation: &InvocationContext,
    mode: BuildMode,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<TargetExecutionSummary> {
    execute_targets(
        &options.targets.batch,
        targets,
        "sfm_jar_build_target",
        cancellation_token,
        |target, cancellation_token| {
            let _target_span = tracing::info_span!(target: ENGINE_TRACE_TARGET,
                "sfm_jar_build_target",
                branch = %target.branch,
                worktree = %target.worktree_path.display(),
            )
            .entered();
            execute_build_target(options, invocation, mode, target, cancellation_token)
        },
    )
}

pub(in crate::jar_build::engine) fn execute_run_targets(
    options: &ProjectBuildRequest,
    invocation: &InvocationContext,
    request: &RunRequest,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<TargetExecutionSummary> {
    execute_targets(
        &options.targets.batch,
        targets,
        "sfm_run_target",
        cancellation_token,
        |target, cancellation_token| {
            let _target_span = tracing::info_span!(target: ENGINE_TRACE_TARGET,
                "sfm_run_target",
                branch = %target.branch,
                worktree = %target.worktree_path.display(),
                kind = request.action.kind().command_name(),
            )
            .entered();
            if let RunAction::GameTestPreview(preview) = &request.action
                && let Some(selection) = preview.game_puppet_filter.as_deref()
            {
                validate_static_puppet_selection_for_target(target, selection)?;
            }
            execute_run_target(options, invocation, request, target, cancellation_token)
        },
    )
}

pub(in crate::jar_build::engine) fn execute_run_test_targets(
    options: &ProjectBuildRequest,
    invocation: &InvocationContext,
    test_options: &RunTestOptions,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<TargetExecutionSummary> {
    execute_targets(
        &options.targets.batch,
        targets,
        "sfm_run_test_target",
        cancellation_token,
        |target, cancellation_token| {
            let _target_span = tracing::info_span!(target: ENGINE_TRACE_TARGET,
                "sfm_run_test_target",
                branch = %target.branch,
                worktree = %target.worktree_path.display(),
            )
            .entered();
            execute_run_test_target(
                options,
                invocation,
                test_options,
                target,
                cancellation_token,
            )
        },
    )
}

pub(in crate::jar_build::engine) fn execute_source_output_targets(
    options: &ProjectBuildRequest,
    invocation: &InvocationContext,
    targets: Vec<WorktreeTarget>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<TargetExecutionSummary> {
    execute_targets(
        &options.targets.batch,
        targets,
        "sfm_source_output_target",
        cancellation_token,
        |target, cancellation_token| {
            let _target_span = tracing::info_span!(target: ENGINE_TRACE_TARGET,
                "sfm_source_output_target",
                branch = %target.branch,
                worktree = %target.worktree_path.display(),
            )
            .entered();
            execute_source_output_target(options, invocation, target, cancellation_token)
        },
    )
}
