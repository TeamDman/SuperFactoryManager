use super::build_cache_lock::acquire_build_cache_lock;
use super::run_target_execution::publish_run_snapshot;
use crate::branch_targets::WorktreeTarget;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildOptions;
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
    options: &BuildOptions,
    test_options: &RunTestOptions,
    target: &WorktreeTarget,
    cancellation_token: &CancellationToken,
) -> eyre::Result<BuildPlan> {
    cancellation_token.bail_if_cancelled()?;
    let plan = create_plan_for_target(options, target, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;
    write_last_plan_output(&plan)?;
    print_plan_summary(&plan);
    cancellation_token.bail_if_cancelled()?;
    let _build_cache_lock = acquire_build_cache_lock(options, &plan, "run compile/test")?;
    execute_build(
        &plan,
        options.explain_rebuild,
        BuildTarget::Run,
        cancellation_token,
    )?;
    cancellation_token.bail_if_cancelled()?;
    write_artifact_lockfile(&plan)?;
    cancellation_token.bail_if_cancelled()?;
    execute_junit_tests(&plan, options.dry_run, test_options, cancellation_token)?;
    if !options.dry_run {
        publish_run_snapshot(&plan, cancellation_token)?;
    }
    Ok(plan)
}
