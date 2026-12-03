use super::build_target_execution::build_action_name;
use super::target_execution_summary::TargetExecutionSummary;
use super::target_operations::execute_build_targets;
use super::target_report_format::finish_target_summary;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildRequest;
use crate::jar_build::BuildSelection;
use crate::jar_build::InvocationContext;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_requested_plan_outputs;
use crate::jar_build::engine::engine_plan::resolve_build_targets;
use crate::jar_build::engine::projection::ProjectionOperation;
use crate::jar_build::engine::projection::invoke_projection_operation;

#[tracing::instrument(target = "sfm_build::jar_build::engine", 
    level = "info",
    skip_all,
    fields(
        selection = ?request.project.targets.selection,
        mode = ?request.mode,
        refresh = request.project.build.cache.refresh,
        explain_rebuild = request.project.build.execution.explain_rebuild,
        dry_run = request.project.build.execution.dry_run,
        allow_local_artifact_cache = request.project.build.artifacts.allow_local_artifact_cache,
        require_portable_artifacts = request.project.build.artifacts.require_portable_artifacts,
        error_action = %request.project.targets.batch.error_action,
        parallelism = %request.project.targets.batch.parallelism,
    )
)]
pub(crate) fn invoke_build(
    request: &BuildRequest,
    invocation: &InvocationContext,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    let options = &request.project;
    eyre::ensure!(
        request.output_name.is_none()
            || matches!(
                &options.targets.selection,
                BuildSelection::Projection { .. }
            ),
        "--output-name requires one explicitly selected projection"
    );
    if matches!(options.targets.selection, BuildSelection::Projection { .. }) {
        return invoke_projection_operation(
            options,
            invocation,
            ProjectionOperation::Build {
                mode: request.mode,
                output_name: request.output_name.as_deref(),
            },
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
    } = execute_build_targets(
        options,
        invocation,
        request.mode,
        targets,
        cancellation_token,
    )?;
    cancellation_token.bail_if_cancelled()?;

    write_requested_plan_outputs(&plans, options.targets.plan_json.as_deref())?;
    finish_target_summary(
        build_action_name(request.mode),
        target_count,
        plans.len(),
        &failures,
        &reports,
    )
}
