use super::build_target_execution::build_action_name;
use super::target_execution_summary::TargetExecutionSummary;
use super::target_operations::execute_build_targets;
use super::target_report_format::finish_target_summary;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildOptions;
use crate::jar_build::BuildSelection;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_requested_plan_outputs;
use crate::jar_build::engine::engine_plan::resolve_build_targets;
use crate::jar_build::engine::projection::ProjectionOperation;
use crate::jar_build::engine::projection::invoke_projection_operation;

#[tracing::instrument(target = "sfm_build::jar_build::engine", 
    level = "info",
    skip_all,
    fields(
        selection = ?options.selection,
        mode = ?options.mode,
        refresh = options.refresh,
        explain_rebuild = options.explain_rebuild,
        dry_run = options.dry_run,
        allow_local_artifact_cache = options.allow_local_artifact_cache,
        require_portable_artifacts = options.require_portable_artifacts,
        error_action = %options.error_action,
        parallelism = %options.parallelism,
    )
)]
pub(crate) fn invoke_build(
    options: &BuildOptions,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    eyre::ensure!(
        options.output_name.is_none()
            || matches!(&options.selection, BuildSelection::Projection { .. }),
        "--output-name requires one explicitly selected projection"
    );
    if matches!(options.selection, BuildSelection::Projection { .. }) {
        return invoke_projection_operation(
            options,
            ProjectionOperation::Build,
            cancellation_token,
        );
    }
    cancellation_token.bail_if_cancelled()?;
    let targets = resolve_build_targets(options)?;
    cancellation_token.bail_if_cancelled()?;
    let target_count = targets.len();
    let TargetExecutionSummary {
        plans,
        failures,
        reports,
    } = execute_build_targets(options, targets, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;

    write_requested_plan_outputs(&plans, options.plan_json.as_deref())?;
    finish_target_summary(
        build_action_name(options),
        target_count,
        plans.len(),
        &failures,
        &reports,
    )
}
