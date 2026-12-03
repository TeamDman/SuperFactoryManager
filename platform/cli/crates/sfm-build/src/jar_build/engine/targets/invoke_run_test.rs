use super::target_execution_summary::TargetExecutionSummary;
use super::target_operations::execute_run_test_targets;
use super::target_report_format::finish_target_summary;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildOptions;
use crate::jar_build::BuildSelection;
use crate::jar_build::RunKind;
use crate::jar_build::RunTestAction;
use crate::jar_build::RunTestOptions;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_requested_plan_outputs;
use crate::jar_build::engine::engine_plan::resolve_build_targets;
use crate::jar_build::engine::junit_inputs;
use crate::jar_build::engine::projection::ProjectionOperation;
use crate::jar_build::engine::projection::invoke_projection_operation;

#[tracing::instrument(target = "sfm_build::jar_build::engine", 
    level = "info",
    skip_all,
    fields(
        selection = ?options.selection,
        action = ?test_options.action,
        filter = test_options.filter.as_deref().unwrap_or(""),
        no_capture = test_options.no_capture,
        refresh = options.refresh,
        explain_rebuild = options.explain_rebuild,
        dry_run = options.dry_run,
        allow_local_artifact_cache = options.allow_local_artifact_cache,
        require_portable_artifacts = options.require_portable_artifacts,
        error_action = %options.error_action,
        parallelism = %options.parallelism,
    )
)]
pub(crate) fn invoke_run_test(
    options: &BuildOptions,
    test_options: &RunTestOptions,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    if matches!(options.selection, BuildSelection::Projection { .. }) {
        let mut admitted = test_options.clone();
        admitted.authority = junit_inputs::enforce_selected(options, cancellation_token)?;
        return invoke_projection_operation(
            options,
            ProjectionOperation::Test(&admitted),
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
    } = execute_run_test_targets(options, test_options, targets, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;

    write_requested_plan_outputs(&plans, options.plan_json.as_deref())?;
    let action_name = match test_options.action {
        RunTestAction::Run => RunKind::Test.command_name(),
        RunTestAction::List => "runTest list",
        RunTestAction::Compile => "runCompile",
    };
    finish_target_summary(action_name, target_count, plans.len(), &failures, &reports)
}
