use super::target_execution_summary::TargetExecutionSummary;
use super::target_operations::execute_run_targets;
use super::target_report_format::finish_target_summary;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildSelection;
use crate::jar_build::InvocationContext;
use crate::jar_build::ProjectBuildRequest;
use crate::jar_build::RunRequest;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_requested_plan_outputs;
use crate::jar_build::engine::engine_plan::resolve_build_targets;
use crate::jar_build::engine::projection::ProjectionOperation;
use crate::jar_build::engine::projection::invoke_projection_operation;

#[tracing::instrument(target = "sfm_build::jar_build::engine", 
    level = "info",
    skip_all,
    fields(
        selection = ?options.targets.selection,
        kind = request.action.kind().command_name(),
        refresh = options.build.cache.refresh,
        explain_rebuild = options.build.execution.explain_rebuild,
        dry_run = options.build.execution.dry_run,
        allow_local_artifact_cache = options.build.artifacts.allow_local_artifact_cache,
        require_portable_artifacts = options.build.artifacts.require_portable_artifacts,
        error_action = %options.targets.batch.error_action,
        parallelism = %options.targets.batch.parallelism,
    )
)]
pub(crate) fn invoke_run(
    options: &ProjectBuildRequest,
    invocation: &InvocationContext,
    request: &RunRequest,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    if matches!(options.targets.selection, BuildSelection::Projection { .. }) {
        return invoke_projection_operation(
            options,
            invocation,
            ProjectionOperation::Run(request),
            cancellation_token,
        );
    }
    cancellation_token.bail_if_cancelled()?;
    let targets = resolve_build_targets(&options.targets.selection, &invocation.app_home)?;
    cancellation_token.bail_if_cancelled()?;
    let target_count = targets.len();
    let TargetExecutionSummary {
        plans,
        failures,
        reports,
    } = execute_run_targets(options, invocation, request, targets, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;

    write_requested_plan_outputs(&plans, options.targets.plan_json.as_deref())?;
    finish_target_summary(
        request.action.kind().command_name(),
        target_count,
        plans.len(),
        &failures,
        &reports,
    )
}
