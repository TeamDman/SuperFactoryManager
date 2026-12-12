use crate::artifact_lock::ArtifactLock;
use crate::cancellation::CancellationToken;
use crate::jar_build::BuildExecutionOptions;
use crate::jar_build::BuildMode;
use crate::jar_build::BuildSelection;
use crate::jar_build::InvocationContext;
#[cfg(test)]
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::ProjectBuildOptions;
use crate::jar_build::ProjectBuildRequest;
use crate::jar_build::ProjectTargets;
use crate::jar_build::RunAction;
use crate::jar_build::RunRequest;
use crate::jar_build::RunTestAction;
use crate::jar_build::RunTestOptions;
use crate::jar_build::SourceJarPath;
use crate::jar_build::SourceOutputCacheRoot;
use crate::jar_build::SourceOutputLayout;
use crate::jar_build::build_snapshot_receipt::BuildSnapshotReceipt;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::RunLaunchState;
use crate::jar_build::engine::compile::BuildProjectIdentity;
use crate::jar_build::engine::compile::NativePlanningOptions;
use crate::jar_build::engine::compile::SdkAvailability;
use crate::jar_build::engine::compile::ensure_projection_smoke_supported;
use crate::jar_build::engine::compile::prepare_catalog_identity;
use crate::jar_build::engine::compile::resolve_native_cache_path;
use crate::jar_build::engine::compile::select_named_pinned_sdk;
use crate::jar_build::engine::compile::with_named_neoform_compile_context;
use crate::jar_build::engine::compile::with_named_neoform_context;
use crate::jar_build::engine::engine_mappings_compare_artifacts::print_plan_summary;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_last_plan_output;
use crate::jar_build::engine::engine_mappings_compare_artifacts::write_requested_plan_outputs;
use crate::jar_build::engine::engine_plan::create_plan_for_project;
use crate::jar_build::engine::engine_run::BuildTarget;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::engine_run::ForgeBuildHolds;
use crate::jar_build::engine::engine_run::execute_build_with_context;
use crate::jar_build::engine::engine_run::execute_game_test_bisect;
use crate::jar_build::engine::engine_run::execute_junit_tests_with_context;
use crate::jar_build::engine::engine_run::execute_project_build;
use crate::jar_build::engine::engine_run::execute_run_with_context;
use crate::jar_build::engine::engine_run::publish_owned_preview_console;
use crate::jar_build::engine::engine_sources::publish_catalog_platform_source;
use crate::jar_build::engine::engine_sources::publish_checked_catalog_source_archive;
use crate::jar_build::engine::engine_sources::write_source_outputs;
use crate::jar_build::engine::fresh_jar_output;
use crate::jar_build::engine::jar::existing_named_candidate;
use crate::jar_build::engine::jar::prepare_fresh_jar_output;
use crate::jar_build::engine::model::BuildPlan;
use crate::jar_build::engine::model::LoaderToolchainKind;
use crate::jar_build::engine::native_cache_root;
use crate::jar_build::engine::targets::acquire_build_cache_lock;
use crate::jar_build::engine::targets::publish_run_snapshot;
use crate::jar_build::source_output_filetree::materialize;
use crate::jdk;
#[cfg(test)]
use crate::paths::AppHome;
use crate::paths::CacheHome;
use crate::paths::CacheHomeRequired;
use crate::source_projection;
use crate::source_projection::ProjectionName;
use crate::source_projection::catalog_owned_project::ProjectionPreparationPhase;
use crate::source_projection::catalog_owned_project::collect_catalog_project_from_metadata;
use crate::source_projection::catalog_project_metadata::CatalogProjectMetadata;
use crate::source_projection::core_catalog::CoreCatalog;
use crate::source_projection::projection_environment::ProjectionEnvironment;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;

#[derive(Clone, Copy)]
pub enum ProjectionOperation<'a> {
    Build {
        mode: BuildMode,
        output_name: Option<&'a str>,
    },
    Run(&'a RunRequest),
    Test(&'a RunTestOptions),
    SourceOutputs(SourceOutputLayout, &'a Mutex<dyn Write + Send + 'a>),
    CatalogPlatformSources(&'a Path, &'a str),
}

impl ProjectionOperation<'_> {
    pub(super) const fn mode(self) -> BuildMode {
        match self {
            Self::Build { mode, .. } => mode,
            _ => BuildMode::Build,
        }
    }

    pub(super) const fn output_name(&self) -> Option<&str> {
        match self {
            Self::Build { output_name, .. } => *output_name,
            _ => None,
        }
    }
}

pub(in crate::jar_build::engine) fn checked_projection_identity(
    metadata: &CatalogProjectMetadata,
    key: &str,
    skip_source_checks: bool,
) -> eyre::Result<BuildProjectIdentity> {
    use crate::source_projection::native_project_target::NATIVE_DEPENDENCY_PROFILE;
    let phase = ProjectionPreparationPhase::start(key, "prepare_projection_identity");
    let environment = metadata.projection_environment(key)?;
    eyre::ensure!(
        !skip_source_checks || environment == ProjectionEnvironment::Dev,
        "--skip-source-checks requires development projections only"
    );
    let collected = collect_catalog_project_from_metadata(metadata, key, false)?;
    let project = match collected.environment() {
        ProjectionEnvironment::Dev => {
            collected.prepare_development_invocation(skip_source_checks)?
        }
        ProjectionEnvironment::Release => collected.admit_release_invocation()?,
    };
    let fingerprint_phase =
        ProjectionPreparationPhase::start(key, "derive_native_source_fingerprint");
    let identity = prepare_catalog_identity(project, NATIVE_DEPENDENCY_PROFILE)?;
    fingerprint_phase.complete();
    phase.complete();
    Ok(identity)
}

pub(in crate::jar_build::engine) fn invoke_projection_operation(
    request: &ProjectBuildRequest,
    invocation: &InvocationContext,
    operation: ProjectionOperation<'_>,
    cancellation: &CancellationToken,
) -> eyre::Result<()> {
    let BuildSelection::Projection { repo_root, .. } = &request.targets.selection else {
        eyre::bail!("projection operation requires projection selection");
    };
    let phase = ProjectionPreparationPhase::start(
        projection_label(&request.targets)?,
        "projection_operation",
    );
    let cache_root = resolve_native_cache_path(
        repo_root.as_path(),
        request.build.cache.root.as_deref(),
        invocation.cache_home.as_ref(),
    );
    let plans = execute_projection_targets(
        &request.targets,
        cancellation,
        |projections| preflight_projection_jar_output(operation, projections.len()),
        |metadata, projection| {
            let identity = checked_projection_identity(
                metadata,
                projection.as_str(),
                request.targets.skip_source_checks,
            )?;
            execute_checked_projection(
                request.build.execution,
                projection.as_str(),
                operation,
                cancellation,
                identity,
                |identity| {
                    prepare_projection_planning(
                        &request.build,
                        invocation,
                        &cache_root,
                        identity,
                        cancellation,
                    )
                },
            )
            .map(Some)
        },
    )?;
    if let ProjectionOperation::SourceOutputs(layout, output) = operation {
        let mut writer = output
            .lock()
            .map_err(|error| eyre::eyre!("Cannot lock source output writer: {error}"))?;
        write_source_outputs(&plans, layout, &mut *writer)?;
    }
    if let ProjectionOperation::CatalogPlatformSources(tree, hash) = operation {
        publish_catalog_platform_source(&plans, tree, hash)?;
    }
    phase.complete();
    Ok(())
}

pub(super) fn projection_label(targets: &ProjectTargets) -> eyre::Result<&str> {
    let BuildSelection::Projection { projections, .. } = &targets.selection else {
        eyre::bail!("projection operation requires projection selection");
    };
    match projections.as_slice() {
        [] => {
            eyre::bail!("specify at least one projection");
        }
        [projection] => Ok(projection.as_str()),
        _ => Ok("multiple projections"),
    }
}

pub(super) fn execute_projection_targets(
    targets: &ProjectTargets,
    cancellation: &CancellationToken,
    preflight: impl FnOnce(&[ProjectionName]) -> eyre::Result<()>,
    execute: impl Fn(&CatalogProjectMetadata, &ProjectionName) -> eyre::Result<Option<BuildPlan>> + Sync,
) -> eyre::Result<Vec<BuildPlan>> {
    use rayon::prelude::*;
    let BuildSelection::Projection {
        repo_root,
        projections,
    } = &targets.selection
    else {
        eyre::bail!("projection operation requires projection selection");
    };
    preflight(projections)?;
    let loaded = CoreCatalog::load_path(repo_root.clone())?;
    preflight_projection_source_checks(&loaded, projections, targets.skip_source_checks)?;
    let metadata = CatalogProjectMetadata::load(loaded)?;
    let limit = targets
        .batch
        .parallelism
        .limit()
        .unwrap_or(1)
        .min(projections.len());
    let pool = targets
        .batch
        .parallelism
        .is_parallel()
        .then(|| rayon::ThreadPoolBuilder::new().num_threads(limit).build())
        .transpose()?;
    let mut plans = Vec::new();
    let mut failures = Vec::new();
    for batch in projections.chunks(limit) {
        cancellation.bail_if_cancelled()?;
        let execute = |projection: &ProjectionName| {
            cancellation.bail_if_cancelled()?;
            execute(&metadata, projection)
        };
        let results = if let Some(pool) = &pool {
            pool.install(|| batch.par_iter().map(execute).collect::<Vec<_>>())
        } else {
            batch.iter().map(execute).collect::<Vec<_>>()
        };
        for (projection, result) in batch.iter().zip(results) {
            match result {
                Ok(Some(plan)) => plans.push(plan),
                Ok(None) => {}
                Err(error) if error.downcast_ref::<CacheHomeRequired>().is_some() => {
                    return Err(error);
                }
                Err(error) => failures.push(format!("{}: {error:#}", projection.as_str())),
            }
        }
        if !failures.is_empty() && !targets.batch.error_action.should_continue() {
            break;
        }
    }
    write_requested_plan_outputs(&plans, targets.plan_json.as_deref())?;
    eyre::ensure!(
        failures.is_empty(),
        "projection operations failed:\n{}",
        failures.join("\n")
    );
    Ok(plans)
}

pub(super) fn preflight_projection_jar_output(
    operation: ProjectionOperation<'_>,
    selected_count: usize,
) -> eyre::Result<()> {
    if let Some(name) = operation.output_name() {
        fresh_jar_output::validate_basename(name)?;
        eyre::ensure!(
            selected_count == 1,
            "--output-name requires exactly one projection and a jar build/plan operation"
        );
    }
    Ok(())
}

pub(super) fn execute_checked_projection(
    execution: BuildExecutionOptions,
    key: &str,
    operation: ProjectionOperation<'_>,
    cancellation: &CancellationToken,
    identity: BuildProjectIdentity,
    prepare: impl FnOnce(&BuildProjectIdentity) -> eyre::Result<NativePlanningOptions>,
) -> eyre::Result<BuildPlan> {
    let phase = ProjectionPreparationPhase::start(key, "prepare_native_operation");
    if let ProjectionOperation::Run(request) = operation {
        ensure_projection_smoke_supported(
            request.action.kind(),
            identity
                .minecraft_dir()
                .join("src/main/java/ca/teamdman/sfm/client/handler/SFMClientSmokeRunHarness.java")
                .is_file(),
        )?;
    }
    let plan_phase = ProjectionPreparationPhase::start(key, "resolve_native_build_plan");
    let mut planning = prepare(&identity)?;
    planning.mode = operation.mode();
    planning.output_name = operation.output_name().map(str::to_owned);
    let plan = create_plan_for_project(&planning, &identity, cancellation)?;
    // A failed admitted attempt drops its plan/capability before strict retry.
    drop(identity);
    tracing::info!(target: ENGINE_TRACE_TARGET,
        projection_key = key,
        minecraft_version = %plan.minecraft_version,
        cache_dir = %plan.cache_dir.display(),
        "Native projection build plan prepared"
    );
    plan_phase.complete();
    phase.complete();
    execute_prepared_projection_operation(execution, key, operation, cancellation, plan)
}

pub(super) fn prepare_projection_planning(
    build: &ProjectBuildOptions,
    invocation: &InvocationContext,
    cache_root: &Path,
    identity: &BuildProjectIdentity,
    cancellation: &CancellationToken,
) -> eyre::Result<NativePlanningOptions> {
    let mut planning = NativePlanningOptions::new(invocation, build, BuildMode::Build);
    let minecraft_dir = identity.minecraft_dir();
    if let Some(java_home) = build.java_home.as_deref() {
        planning.derived_cache_root = Some(native_cache_root::NativeCacheRoot::acquire(
            cache_root,
            identity.repository_root(),
            &minecraft_dir,
            java_home,
            cancellation,
        )?);
    } else {
        let required_major = if let Some(target) = identity.catalog_target() {
            source_projection::native_project_target::native_tool_java_major(
                &target.receipt.target_id,
                &target.receipt.minecraft_version,
                target.receipt.java_major,
            )?
        } else {
            eyre::bail!("selected projection has no checked Java toolchain requirement");
        };
        if let Some(selected) = select_named_pinned_sdk(
            &invocation.host,
            cache_root,
            identity.repository_root(),
            &minecraft_dir,
            required_major,
            SdkAvailability::InstallIfMissing,
            cancellation,
        )? {
            planning.java_home = Some(selected.home().to_path_buf());
            planning.derived_cache_root = Some(selected.owner());
            planning.pinned_sdk = Some(selected);
        } else {
            let java = jdk::resolve_exact_java_for_minecraft_dir(
                &invocation.host,
                &minecraft_dir,
                required_major,
                None,
                &CacheHome(cache_root.to_path_buf()),
            )?;
            let home = java.home.ok_or_else(|| {
                eyre::eyre!(
                    "selected Java {} has no JDK home; install a checked JDK or pass --java-home",
                    java.executable.display()
                )
            })?;
            planning.derived_cache_root = Some(native_cache_root::NativeCacheRoot::acquire(
                cache_root,
                identity.repository_root(),
                &minecraft_dir,
                &home,
                cancellation,
            )?);
            planning.java_home = Some(home);
        }
    }
    Ok(planning)
}

pub(in crate::jar_build::engine) fn execute_prepared_projection_operation(
    execution: BuildExecutionOptions,
    key: &str,
    operation: ProjectionOperation<'_>,
    cancellation: &CancellationToken,
    plan: BuildPlan,
) -> eyre::Result<BuildPlan> {
    write_last_plan_output(&plan)?;
    print_plan_summary(&plan);
    if matches!(operation.mode(), BuildMode::Plan)
        || (execution.dry_run
            && matches!(
                operation,
                ProjectionOperation::Build { .. } | ProjectionOperation::Run(_)
            ))
    {
        return Ok(plan);
    }
    let lock_phase = ProjectionPreparationPhase::start(key, "acquire_native_build_cache_lock");
    let mut lock = Some(acquire_build_cache_lock(
        execution.wait_for_build_lock,
        &plan,
        "projection build/run/test",
    )?);
    lock_phase.complete();
    // Retain destination ancestry while this invocation may build and publish.
    let _fresh_output_admission = if plan.reuse_named_candidate
        && plan.output_name.is_some()
        && existing_named_candidate(&plan.minecraft_dir, &plan.rust_output_jar)?
    {
        None
    } else {
        prepare_fresh_jar_output(&plan)?
    };
    let target = match operation {
        ProjectionOperation::Build { .. } => BuildTarget::Jar,
        ProjectionOperation::SourceOutputs(_, _)
        | ProjectionOperation::CatalogPlatformSources(_, _) => BuildTarget::SourceOutputs,
        ProjectionOperation::Run(_) => BuildTarget::Run,
        ProjectionOperation::Test(test_options) => match test_options.action {
            RunTestAction::Run | RunTestAction::List => BuildTarget::UnitTest,
            RunTestAction::Compile => BuildTarget::Run,
        },
    };
    let mut snapshot = None;
    let mut consume = |context: &ExecutionContext<'_>,
                       build_holds: Option<&mut ForgeBuildHolds>| {
        consume_projection_runtime(
            execution.dry_run,
            context,
            operation,
            &mut lock,
            build_holds,
            &mut snapshot,
        )
    };
    if plan.loader_toolchain.kind == LoaderToolchainKind::NeoGradleUserdev {
        let context = ExecutionContext::new(&plan, cancellation.clone())?;
        execute_neoform_projection_operation(&context, target, operation, consume)?;
    } else {
        let build_started = Instant::now();
        let context = ExecutionContext::new(&plan, cancellation.clone())?;
        let held = execute_build_with_context(
            &plan,
            &context,
            execution.explain_rebuild,
            target,
            cancellation,
        )?;
        tracing::info!(target: ENGINE_TRACE_TARGET,
            phase = "warm_run_build",
            elapsed_ms = build_started.elapsed().as_millis(),
            "warm_run_stage"
        );
        let mut held = held;
        held.dependency_remaps.clear();
        consume(&context, Some(&mut held))?;
    }
    Ok(plan)
}

fn execute_neoform_projection_operation(
    context: &ExecutionContext<'_>,
    target: BuildTarget,
    operation: ProjectionOperation<'_>,
    mut consume: impl FnMut(&ExecutionContext<'_>, Option<&mut ForgeBuildHolds>) -> eyre::Result<()>,
) -> eyre::Result<()> {
    match operation {
        ProjectionOperation::CatalogPlatformSources(tree, hash) => {
            with_named_neoform_context(context, |held, sources, _origin| {
                publish_checked_catalog_source_archive(sources, tree, hash)?;
                consume(held, None)
            })
        }
        ProjectionOperation::SourceOutputs(layout, output) => {
            with_named_neoform_context(context, |held, sources, _origin| {
                // Materialize filetrees while the verified NeoForm source is held.
                let filetree;
                let path = match layout {
                    SourceOutputLayout::Jar => sources,
                    SourceOutputLayout::Filetree => {
                        filetree = neoform_source_filetree_path(held, sources)?;
                        &filetree
                    }
                };
                let mut writer = output
                    .lock()
                    .map_err(|error| eyre::eyre!("Cannot lock source output writer: {error}"))?;
                writeln!(writer, "{}", path.display())?;
                consume(held, None)
            })
        }
        _ => with_named_neoform_compile_context(context, |held| {
            execute_project_build(held, target, Instant::now())?;
            consume(held, None)
        }),
    }
}

fn snapshot_for_consumer<'a>(
    slot: &'a mut Option<BuildSnapshotReceipt>,
    plan: &BuildPlan,
    cancellation: &CancellationToken,
) -> eyre::Result<&'a BuildSnapshotReceipt> {
    match slot {
        Some(snapshot) => Ok(snapshot),
        None => Ok(slot.insert(publish_run_snapshot(plan, cancellation)?)),
    }
}

pub(in crate::jar_build::engine) fn consume_projection_runtime(
    dry_run: bool,
    context: &ExecutionContext<'_>,
    operation: ProjectionOperation<'_>,
    lock: &mut Option<ArtifactLock>,
    mut build_holds: Option<&mut ForgeBuildHolds>,
    snapshot: &mut Option<BuildSnapshotReceipt>,
) -> eyre::Result<()> {
    let plan = context.plan;
    let cancellation = &context.cancellation_token;
    match operation {
        ProjectionOperation::Run(request) => {
            if request.action.hotswap_port().is_some() {
                jdk::ensure_hotswap_runtime(&plan.java.version_output)?;
            }
            let snapshot_started = Instant::now();
            let snapshot = snapshot_for_consumer(snapshot, plan, cancellation)?;
            tracing::info!(target: ENGINE_TRACE_TARGET,
                phase = "warm_run_snapshot_publish",
                elapsed_ms = snapshot_started.elapsed().as_millis(),
                "warm_run_stage"
            );
            let mut owned_log = None;
            let result = if let RunAction::GameTestServer(game_test) = &request.action
                && game_test.game_test_bisect.is_some()
            {
                if let Some(held) = build_holds.as_deref_mut() {
                    held.release_prelaunch_input_owners(context)?;
                }
                execute_game_test_bisect(
                    context,
                    snapshot,
                    &request.launch,
                    game_test,
                    dry_run,
                    lock,
                )
            } else {
                execute_run_with_context(
                    context,
                    snapshot,
                    request,
                    dry_run,
                    RunLaunchState {
                        build_cache_lock: lock,
                        owned_console_log: &mut owned_log,
                        build_holds,
                    },
                )
            };
            if matches!(request.action, RunAction::GameTestPreview(_))
                && !dry_run
                && let Some(log) = owned_log
            {
                publish_owned_preview_console(&log, &plan.minecraft_dir)?;
            }
            tracing::info!(target: ENGINE_TRACE_TARGET,
                phase = "warm_run_execute_run",
                elapsed_ms = snapshot_started.elapsed().as_millis(),
                "warm_run_stage"
            );
            result
        }
        ProjectionOperation::Test(test_options) => {
            execute_junit_tests_with_context(context, dry_run, test_options)?;
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Validate every selected key before the first projection can synchronize or
/// acquire anything. A mixed selector cannot partially prepare development.
fn preflight_projection_source_checks(
    loaded: &CoreCatalog,
    projections: &[ProjectionName],
    skip: bool,
) -> eyre::Result<()> {
    if !skip {
        return Ok(());
    }
    for projection in projections {
        let key = projection.as_str();
        let entry = loaded.catalog.0.get(key).ok_or_else(|| {
            eyre::eyre!(
                "projection not found: {key}\n\nAvailable projections:\n{}",
                loaded.catalog.format_available()
            )
        })?;
        eyre::ensure!(
            entry.environment == ProjectionEnvironment::Dev,
            "--skip-source-checks requires development projections only; selected release projection: {key}"
        );
    }
    Ok(())
}

pub(in crate::jar_build::engine) fn neoform_source_filetree_path(
    held: &ExecutionContext<'_>,
    sources: &Path,
) -> eyre::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(cache) = held.held_linux_dependencies {
        return cache.materialize_sources(sources, &held.cancellation_token);
    }
    let tree = materialize(
        &SourceOutputCacheRoot::new(held.plan.cache_dir.clone()),
        &SourceJarPath::new(sources.to_path_buf()),
    )?;
    Ok(tree.into_path_buf())
}

#[cfg(test)]
mod invocation_source_policy_tests {
    use super::*;
    use crate::jar_build::JavaTrustConfig;
    use crate::jar_build::TargetBatchOptions;
    use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
    use crate::source_projection::sfm_repo_path::SfmRepoPath;
    use std::slice;

    #[test]
    fn fresh_jar_output_invalid_selection_and_names_fail_before_preparation() -> eyre::Result<()> {
        let fixture = Fixture::new_for_target("1.19.2");
        let repo_root = SfmRepoPath::try_from(fixture.repository())?;
        let dev = ProjectionName::try_from(Fixture::key(0, "dev"))?;
        let release = ProjectionName::try_from(Fixture::key(0, "release"))?;
        let plan_json = fixture.repository().join("must-not-write-output-plan.json");
        let invocation = InvocationContext {
            host: MinecraftToolchainEnvironment::default(),
            java_trust: JavaTrustConfig::default(),
            app_home: AppHome(fixture.repository().join("app-home")),
            cache_home: None,
        };
        let mut options = ProjectBuildRequest {
            targets: ProjectTargets {
                selection: BuildSelection::Projection {
                    repo_root: repo_root.clone(),
                    projections: vec![dev.clone(), release],
                },
                skip_source_checks: false,
                batch: TargetBatchOptions::default(),
                plan_json: Some(plan_json.clone()),
            },
            build: ProjectBuildOptions {
                execution: BuildExecutionOptions {
                    dry_run: true,
                    ..Default::default()
                },
                ..Default::default()
            },
        };
        let error = invoke_projection_operation(
            &options,
            &invocation,
            ProjectionOperation::Build {
                mode: BuildMode::Plan,
                output_name: Some("fresh.jar"),
            },
            &CancellationToken::new(),
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("exactly one projection"),
            "{error:?}"
        );
        assert!(!plan_json.exists());
        assert!(
            !fixture
                .repository()
                .join("platform/minecraft/projections")
                .exists()
        );
        options.targets.selection = BuildSelection::Projection {
            repo_root,
            projections: vec![dev],
        };
        for name in ["../escape.jar", "CON.jar", "fresh.jar:stream"] {
            let error = invoke_projection_operation(
                &options,
                &invocation,
                ProjectionOperation::Build {
                    mode: BuildMode::Plan,
                    output_name: Some(name),
                },
                &CancellationToken::new(),
            )
            .unwrap_err();
            assert!(error.to_string().contains("fresh JAR name"), "{error:?}");
            assert!(!plan_json.exists());
            assert!(
                !fixture
                    .repository()
                    .join("platform/minecraft/projections")
                    .exists()
            );
        }
        Ok(())
    }

    #[test]
    fn skip_source_checks_rejects_release_and_mixed_selection_before_writes() -> eyre::Result<()> {
        let fixture = Fixture::new_for_target("1.19.2");
        let repo_root = SfmRepoPath::try_from(fixture.repository())?;
        let loaded = CoreCatalog::load_path(repo_root.clone())?;
        let dev = ProjectionName::try_from(Fixture::key(0, "dev"))?;
        let release = ProjectionName::try_from(Fixture::key(0, "release"))?;
        preflight_projection_source_checks(&loaded, slice::from_ref(&dev), true).unwrap();
        for keys in [vec![release.clone()], vec![dev.clone(), release.clone()]] {
            assert!(preflight_projection_source_checks(&loaded, &keys, true).is_err());
        }
        let plan_json = fixture.repository().join("must-not-write-plan.json");
        let invocation = InvocationContext {
            host: MinecraftToolchainEnvironment::default(),
            java_trust: JavaTrustConfig::default(),
            app_home: AppHome(fixture.repository().join("app-home")),
            cache_home: None,
        };
        let options = ProjectBuildRequest {
            targets: ProjectTargets {
                selection: BuildSelection::Projection {
                    repo_root: repo_root.clone(),
                    projections: vec![dev.clone(), release.clone()],
                },
                skip_source_checks: true,
                batch: TargetBatchOptions::default(),
                plan_json: Some(plan_json.clone()),
            },
            build: ProjectBuildOptions {
                execution: BuildExecutionOptions {
                    dry_run: true,
                    ..Default::default()
                },
                ..Default::default()
            },
        };
        let error = invoke_projection_operation(
            &options,
            &invocation,
            ProjectionOperation::Build {
                mode: BuildMode::Plan,
                output_name: None,
            },
            &CancellationToken::new(),
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("selected release projection"),
            "{error:?}"
        );
        assert!(!plan_json.exists());
        assert!(
            !fixture
                .repository()
                .join("platform/minecraft/projections")
                .exists()
        );
        preflight_projection_source_checks(&loaded, &[dev, release], false).unwrap();
        Ok(())
    }
}
