use super::target_execution_summary::TargetExecutionSummary;
use super::target_operations::execute_run_test_targets;
use super::target_report_format::finish_target_summary;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildSelection;
use crate::jar_build::InvocationContext;
use crate::jar_build::ProjectBuildRequest;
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
        selection = ?options.targets.selection,
        action = ?test_options.action,
        filter = test_options.filter.as_deref().unwrap_or(""),
        no_capture = test_options.no_capture,
        refresh = options.build.cache.refresh,
        explain_rebuild = options.build.execution.explain_rebuild,
        dry_run = options.build.execution.dry_run,
        allow_local_artifact_cache = options.build.artifacts.allow_local_artifact_cache,
        require_portable_artifacts = options.build.artifacts.require_portable_artifacts,
        error_action = %options.targets.batch.error_action,
        parallelism = %options.targets.batch.parallelism,
    )
)]
pub(crate) fn invoke_run_test(
    options: &ProjectBuildRequest,
    invocation: &InvocationContext,
    test_options: &RunTestOptions,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    if matches!(options.targets.selection, BuildSelection::Projection { .. }) {
        let mut admitted = test_options.clone();
        admitted.authority = junit_inputs::enforce_selected(
            &options.targets.selection,
            options.build.cache.root.as_deref(),
            cancellation_token,
        )?;
        return invoke_projection_operation(
            options,
            invocation,
            ProjectionOperation::Test(&admitted),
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
    } = execute_run_test_targets(
        options,
        invocation,
        test_options,
        targets,
        cancellation_token,
    )?;
    cancellation_token.bail_if_cancelled()?;

    write_requested_plan_outputs(&plans, options.targets.plan_json.as_deref())?;
    let action_name = match test_options.action {
        RunTestAction::Run => RunKind::Test.command_name(),
        RunTestAction::List => "runTest list",
        RunTestAction::Compile => "runCompile",
    };
    finish_target_summary(action_name, target_count, plans.len(), &failures, &reports)
}
