use super::build_cache_lock::acquire_build_cache_lock;
use crate::branch_targets::WorktreeTarget;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildMode;
use crate::jar_build::BuildOptions;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_mappings_compare_artifacts::print_plan_summary;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_artifact_lockfile;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_last_plan_output;
use crate::jar_build::engine::engine_plan::create_plan_for_target;
use crate::jar_build::engine::engine_run::BuildTarget;
use crate::jar_build::engine::engine_run::execute_build;
use crate::jar_build::engine::model::BuildPlan;

pub(in crate::jar_build::engine) fn execute_build_target(
    options: &BuildOptions,
    target: &WorktreeTarget,
    cancellation_token: &CancellationToken,
) -> eyre::Result<BuildPlan> {
    cancellation_token.bail_if_cancelled()?;
    let plan = create_plan_for_target(options, target, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;
    write_last_plan_output(&plan)?;
    print_plan_summary(&plan);
    cancellation_token.bail_if_cancelled()?;

    match options.mode {
        BuildMode::Plan => write_artifact_lockfile(&plan)?,
        BuildMode::Build if options.dry_run => {
            tracing::info!(target: ENGINE_TRACE_TARGET,
                "Jar build dry-run: resolved plan and lockfile; skipped build execution."
            );
            tracing::info!(target: ENGINE_TRACE_TARGET, "jar_build_dry_run_skip_execution");
            write_artifact_lockfile(&plan)?;
        }
        BuildMode::Build => {
            let _build_cache_lock = acquire_build_cache_lock(options, &plan, "jar build")?;
            execute_build(
                &plan,
                options.explain_rebuild,
                BuildTarget::Jar,
                cancellation_token,
            )?;
            cancellation_token.bail_if_cancelled()?;
            write_artifact_lockfile(&plan)?;
        }
    }

    Ok(plan)
}

pub(in crate::jar_build::engine) fn build_action_name(options: &BuildOptions) -> &'static str {
    match options.mode {
        BuildMode::Plan => "jar plan",
        BuildMode::Build => "jar build",
    }
}
