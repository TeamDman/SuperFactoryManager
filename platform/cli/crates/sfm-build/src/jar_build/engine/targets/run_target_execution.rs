use super::build_cache_lock::acquire_build_cache_lock;
use crate::branch_targets::WorktreeTarget;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildExecutionOptions;
use crate::jar_build::BuildMode;
use crate::jar_build::InvocationContext;
use crate::jar_build::ProjectBuildRequest;
use crate::jar_build::RunAction;
use crate::jar_build::RunKind;
use crate::jar_build::RunRequest;
use crate::jar_build::build_snapshot_receipt::BuildSnapshotPublicationRequest;
use crate::jar_build::build_snapshot_receipt::BuildSnapshotReceipt;
use crate::jar_build::build_snapshot_receipt::checked_descendant;
use crate::jar_build::build_snapshot_receipt::ensure_owned_directory;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::engine_mappings_compare_artifacts::print_plan_summary;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_artifact_lockfile;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_last_plan_output;
use crate::jar_build::engine::engine_plan::create_plan_for_target;
use crate::jar_build::engine::engine_run::BuildTarget;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::engine_run::execute_build;
use crate::jar_build::engine::engine_run::execute_game_test_bisect;
use crate::jar_build::engine::engine_run::execute_run;
use crate::jar_build::engine::model::BuildPlan;
use crate::jar_build::nfrt_preparation_phase::NfrtPreparationPhase;
use crate::jdk;

pub(in crate::jar_build::engine) fn execute_run_target(
    options: &ProjectBuildRequest,
    invocation: &InvocationContext,
    request: &RunRequest,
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
    execute_prepared_run_target(options.build.execution, request, plan, cancellation_token)
}

pub(in crate::jar_build::engine) fn execute_prepared_run_target(
    execution: BuildExecutionOptions,
    request: &RunRequest,
    plan: BuildPlan,
    cancellation_token: &CancellationToken,
) -> eyre::Result<BuildPlan> {
    if request.action.hotswap_port().is_some() {
        jdk::ensure_hotswap_runtime(&plan.java.version_output)?;
    }
    cancellation_token.bail_if_cancelled()?;
    write_last_plan_output(&plan)?;
    print_plan_summary(&plan);
    if execution.dry_run {
        tracing::info!(target: ENGINE_TRACE_TARGET,
            kind = request.action.kind().command_name(),
            "Run plan prepared; compilation, success publication and runtime allocation were skipped"
        );
        return Ok(plan);
    }
    cancellation_token.bail_if_cancelled()?;
    let mut build_cache_lock = Some(acquire_build_cache_lock(
        execution.wait_for_build_lock,
        &plan,
        request.action.kind().command_name(),
    )?);
    execute_build(
        &plan,
        execution.explain_rebuild,
        BuildTarget::Run,
        cancellation_token,
    )?;
    cancellation_token.bail_if_cancelled()?;
    write_artifact_lockfile(&plan)?;
    cancellation_token.bail_if_cancelled()?;
    let snapshot = publish_run_snapshot(&plan, cancellation_token)?;
    if let RunAction::GameTestServer(game_test) = &request.action
        && game_test.game_test_bisect.is_some()
    {
        execute_game_test_bisect(
            &ExecutionContext::new(&plan, cancellation_token.clone())?,
            &snapshot,
            &request.launch,
            game_test,
            execution.dry_run,
            &mut build_cache_lock,
        )?;
    } else {
        let _owned_log = execute_run(
            &plan,
            &snapshot,
            request,
            execution.dry_run,
            cancellation_token,
            &mut build_cache_lock,
        )?;
    }
    Ok(plan)
}

pub(in crate::jar_build::engine) fn releases_build_cache_lock_before_launch(kind: RunKind) -> bool {
    !matches!(kind, RunKind::Test)
}

fn recheck_run_snapshot_source(plan: &BuildPlan) -> eyre::Result<()> {
    plan.recheck_named_inputs()
}

pub(in crate::jar_build::engine) fn publish_run_snapshot(
    plan: &BuildPlan,
    cancellation: &CancellationToken,
) -> eyre::Result<BuildSnapshotReceipt> {
    cancellation.bail_if_cancelled()?;
    NfrtPreparationPhase::run("snapshot.final_source_check", || {
        recheck_run_snapshot_source(plan)
    })?;
    NfrtPreparationPhase::run("snapshot.final_sdk_check", || {
        plan.recheck_named_sdk_strict()
    })?;
    let java = jdk::ResolvedJava {
        executable: plan.java.executable.clone(),
        home: plan.java.home.clone(),
        version_output: plan.java.version_output.clone(),
        major_version: plan.java.major_version,
        selection: plan.java.selection.clone(),
        pin_url: plan.java.pin_url.clone(),
        pin_sha512: plan.java.pin_sha512.clone(),
    };
    // Reuse the existing locked dependency/loader values; compare their
    // canonical bytes directly rather than adding a presentation-only digest.
    let runtime_contract = facet_json::to_string(&(
        plan.minecraft_version.as_str(),
        &plan.loader_toolchain,
        &plan.dependencies,
        &plan.properties,
    ))?;
    let (_source_ancestry, snapshot_cache_dir) = if let Some(root) = &plan.derived_cache_root
        && plan.cache_dir.starts_with(root)
    {
        let owner = plan
            .cache_owner
            .as_ref()
            .filter(|owner| owner.path() == root)
            .ok_or_else(|| eyre::eyre!("shared compiler source lost its guarded cache root"))?;
        eyre::ensure!(
            !checked_descendant(root, &plan.cache_dir)?
                .as_os_str()
                .is_empty(),
            "shared compiler source is outside its guarded cache root"
        );
        let source = plan.cache_dir.join("project");
        let ancestry = owner.guard_artifact_parent(&source, cancellation)?;
        eyre::ensure!(
            !ancestry.is_empty(),
            "shared compiler source has no retained ancestry"
        );
        let destination = plan.minecraft_dir.join("build/sfm-runtime-native");
        ensure_owned_directory(&plan.minecraft_dir, &destination)?;
        (ancestry, destination)
    } else {
        (Vec::new(), plan.cache_dir.clone())
    };
    let snapshot = BuildSnapshotReceipt::publish_from_source_cache_cancellable(
        BuildSnapshotPublicationRequest {
            minecraft_dir: &plan.minecraft_dir,
            cache_dir: &snapshot_cache_dir,
            source_cache_dir: &plan.cache_dir,
            minecraft_version: plan.minecraft_version.as_str(),
            java: &java,
            project_dir: &plan.cache_dir.join("project"),
            identities: (&plan.java.cache_identity(), &runtime_contract),
        },
        cancellation,
    )?;
    tracing::info!(target: ENGINE_TRACE_TARGET, receipt = %snapshot.receipt_path().display(),
        "Successful runtime compile snapshot; applying it to a live game requires explicit run hotswap");
    Ok(snapshot)
}
