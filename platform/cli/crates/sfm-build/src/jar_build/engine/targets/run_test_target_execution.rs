use super::build_cache_lock::acquire_build_cache_lock;
use crate::branch_targets::WorktreeTarget;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildMode;
use crate::jar_build::InvocationContext;
use crate::jar_build::ProjectBuildRequest;
use crate::jar_build::RunTestAction;
use crate::jar_build::RunTestOptions;
use crate::jar_build::engine::engine_mappings_compare_artifacts::print_plan_summary;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_artifact_lockfile;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_last_plan_output;
use crate::jar_build::engine::engine_plan::create_plan_for_target;
use crate::jar_build::engine::engine_run::BuildTarget;
use crate::jar_build::engine::engine_run::execute_build;
use crate::jar_build::engine::engine_run::execute_junit_tests;
use crate::jar_build::engine::model::BuildPlan;

pub(in crate::jar_build::engine) fn execute_run_test_target(
    options: &ProjectBuildRequest,
    invocation: &InvocationContext,
    test_options: &RunTestOptions,
    target: &WorktreeTarget,
    cancellation_token: &CancellationToken,
) -> eyre::Result<BuildPlan> {
    cancellation_token.bail_if_cancelled()?;
    let plan = create_plan_for_target(
        options,
        invocation,
        BuildMode::Build,
        target,
        cancellation_token,
    )?;
    cancellation_token.bail_if_cancelled()?;
    write_last_plan_output(&plan)?;
    print_plan_summary(&plan);
    cancellation_token.bail_if_cancelled()?;
    let _build_cache_lock = acquire_build_cache_lock(
        options.build.execution.wait_for_build_lock,
        &plan,
        "run compile/test",
    )?;
    let build_target = match test_options.action {
        RunTestAction::Run | RunTestAction::List => BuildTarget::UnitTest,
        RunTestAction::Compile => BuildTarget::Run,
    };
    execute_build(
        &plan,
        options.build.execution.explain_rebuild,
        build_target,
        cancellation_token,
    )?;
    cancellation_token.bail_if_cancelled()?;
    write_artifact_lockfile(&plan)?;
    cancellation_token.bail_if_cancelled()?;
    execute_junit_tests(
        &plan,
        options.build.execution.dry_run,
        test_options,
        cancellation_token,
    )?;
    Ok(plan)
}
