use super::projection_operation::ProjectionOperation;
use super::projection_operation::invoke_projection_operation;
use crate::branch_targets::WorktreeTarget;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildMode;
use crate::jar_build::BuildOptions;
use crate::jar_build::BuildSelection;
use crate::jar_build::SourceOutputOptions;
use crate::jar_build::engine::engine_mappings_compare_artifacts::print_plan_summary;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_artifact_lockfile;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_last_plan_output;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_requested_plan_outputs;
use crate::jar_build::engine::engine_plan::create_plan_for_target;
use crate::jar_build::engine::engine_plan::resolve_build_targets;
use crate::jar_build::engine::engine_run::BuildTarget;
use crate::jar_build::engine::engine_run::execute_build;
use crate::jar_build::engine::engine_sources::write_source_outputs;
use crate::jar_build::engine::model::BuildPlan;
use crate::jar_build::engine::targets::TargetExecutionSummary;
use crate::jar_build::engine::targets::acquire_build_cache_lock;
use crate::jar_build::engine::targets::execute_source_output_targets;
use crate::jar_build::engine::targets::finish_target_summary;
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

#[tracing::instrument(target = "sfm_build::jar_build::engine", 
    level = "info",
    skip_all,
    fields(
        selection = ?options.build.selection,
        layout = %options.layout,
        refresh = options.build.refresh,
        explain_rebuild = options.build.explain_rebuild,
        allow_local_artifact_cache = options.build.allow_local_artifact_cache,
        require_portable_artifacts = options.build.require_portable_artifacts,
        error_action = %options.build.error_action,
        parallelism = %options.build.parallelism,
    )
)]
pub(crate) fn invoke_source_outputs(
    options: &SourceOutputOptions,
    cancellation_token: &CancellationToken,
    output: &mut (impl Write + Send),
) -> eyre::Result<()> {
    if options.build.dry_run {
        eyre::bail!(
            "dependency source acquire does not support --dry-run because it must materialize outputs"
        );
    }
    if matches!(options.build.selection, BuildSelection::Projection { .. }) {
        return invoke_projection_operation(
            &options.build,
            ProjectionOperation::SourceOutputs(options.layout, &Mutex::new(output)),
            cancellation_token,
        );
    }

    cancellation_token.bail_if_cancelled()?;
    let targets = resolve_build_targets(&options.build)?;
    cancellation_token.bail_if_cancelled()?;
    let target_count = targets.len();
    let TargetExecutionSummary {
        plans,
        failures,
        reports,
    } = execute_source_output_targets(&options.build, targets, cancellation_token)?;
    cancellation_token.bail_if_cancelled()?;

    write_requested_plan_outputs(&plans, options.build.plan_json.as_deref())?;
    write_source_outputs(&plans, options.layout, output)?;
    finish_target_summary(
        "dependency source acquire",
        target_count,
        plans.len(),
        &failures,
        &reports,
    )
}

pub(crate) fn invoke_catalog_platform_source_output(
    options: &BuildOptions,
    tree: &Path,
    expected_sha256: &str,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    eyre::ensure!(
        matches!(options.selection, BuildSelection::Projection { .. })
            && matches!(options.mode, BuildMode::Build)
            && !options.dry_run,
        "catalog platform source publication requires one built projection"
    );
    invoke_projection_operation(
        options,
        ProjectionOperation::CatalogPlatformSources(tree, expected_sha256),
        cancellation_token,
    )
}

pub(in crate::jar_build::engine) fn execute_source_output_target(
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
    let _build_cache_lock = acquire_build_cache_lock(options, &plan, "source output")?;
    execute_build(
        &plan,
        options.explain_rebuild,
        BuildTarget::SourceOutputs,
        cancellation_token,
    )?;
    cancellation_token.bail_if_cancelled()?;
    write_artifact_lockfile(&plan)?;
    Ok(plan)
}
