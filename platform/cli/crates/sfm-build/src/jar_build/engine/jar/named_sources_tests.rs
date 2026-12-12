//! Parser/admission and synthetic consumer mechanics, not public real-game receipts.
use super::named_jar::require_named_native_target;
use super::named_sources::named_source_output_report;
use super::named_sources::preflight_named_source_output_target;
use super::named_sources::validate_named_source_output_project;
use crate::cancellation::CancellationToken;
use crate::jar_build::SourceOutputLayout;
use crate::jar_build::engine::NamedSourceOrigin;
use crate::jar_build::engine::compile::prepare_catalog_identity;
use crate::jar_build::engine::engine_run::BuildTarget;
use crate::jar_build::engine::engine_run::ExecutionContext;
use crate::jar_build::engine::linux_forge_cache::State;
use crate::jar_build::engine::model::BuildPlan;
use crate::jar_build::engine::tests::minimal_plan_for_paths;
use crate::source_projection::catalog_owned_project::CatalogOwnedProject;
use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
use crate::source_projection::core_release_project_role_fixtures::projected_test_lock;
use crate::source_projection::native_project_target::NATIVE_DEPENDENCY_PROFILE;
use crate::source_projection::projection_definition::SUPPORTED_TARGETS;
use std::fs;
use std::path::Path;

fn schema4_project(
    target: &str,
    environment: &str,
) -> eyre::Result<(Fixture, CatalogOwnedProject)> {
    let mut fixture = Fixture::new_for_target(target);
    let slot = SUPPORTED_TARGETS
        .iter()
        .position(|(candidate, _)| *candidate == target)
        .ok_or_else(|| eyre::eyre!("unknown target {target}"))?;
    fixture.set_project_file_for(
        target,
        "sfm-toolchain.lock.json",
        "sfm-toolchain.lock.json",
        projected_test_lock(target, 4),
        false,
    )?;
    let key = Fixture::key(slot, environment);
    fixture.publish(&key);
    let project = fixture.collect(&key)?.check_current()?;
    Ok((fixture, project))
}

#[test]
fn released_forge_source_admission_preserves_four_targets_and_live_owners() -> eyre::Result<()> {
    for target in ["1.19.2", "1.19.4", "1.20", "1.20.1"] {
        preflight_named_source_output_target(target, target)?;
        assert!(preflight_named_source_output_target(target, "wrong-target").is_err());
        let (_fixture, released) = schema4_project(target, "release")?;
        validate_named_source_output_project(&released)?;
        let (_dev_fixture, dev) = schema4_project(target, "dev")?;
        assert!(validate_named_source_output_project(&dev).is_err());
        fs::write(
            released.project_root().join("sfm-toolchain.lock.json"),
            b"changed lock",
        )?;
        assert!(validate_named_source_output_project(&released).is_err());
    }
    Ok(())
}

fn plan(project: CatalogOwnedProject, root: &Path) -> eyre::Result<BuildPlan> {
    let mut plan = minimal_plan_for_paths();
    let identity = prepare_catalog_identity(project, NATIVE_DEPENDENCY_PROFILE)?;
    plan.minecraft_dir = identity.minecraft_dir();
    plan.cache_dir = root.join("project-cache");
    plan.identity = identity;
    Ok(plan)
}

#[test]
#[cfg(target_os = "linux")]
fn released_sources_admission_preserves_exact_target_owner_and_lock() -> eyre::Result<()> {
    preflight_named_source_output_target("1.20.2", "1.20.2")?;
    for (target, minecraft) in [
        ("1.20.2", "1.20.3"),
        ("1.21.0", "1.21.0"),
        ("unknown", "1.20.2"),
    ] {
        assert!(preflight_named_source_output_target(target, minecraft).is_err());
    }
    for environment in ["release", "dev"] {
        let (_fixture, project) = schema4_project("1.20.2", environment)?;
        assert_eq!(
            validate_named_source_output_project(&project).is_ok(),
            environment == "release"
        );
    }
    for changed in ["sfm-toolchain.lock.json", "src/main/java/Shared.java"] {
        let (_fixture, project) = schema4_project("1.20.2", "release")?;
        validate_named_source_output_project(&project)?;
        fs::write(
            project.project_root().join(changed),
            b"changed after admission",
        )?;
        assert!(validate_named_source_output_project(&project).is_err());
    }
    // Source admission must not widen generic native build targets.
    assert!(require_named_native_target(true, BuildTarget::SourceOutputs).is_err());
    Ok(())
}

#[cfg(target_os = "linux")]
fn test_execution_context(plan: &BuildPlan) -> ExecutionContext<'_> {
    ExecutionContext {
        plan,
        forbidden_input_roots: Vec::new(),
        allowed_input_dirs: std::sync::RwLock::new(std::collections::HashSet::new()),
        cancellation_token: CancellationToken::new(),
        minecraft_libraries_cache: std::sync::Mutex::new(None),
        #[cfg(any(windows, target_os = "linux"))]
        forge_sdk_image: std::sync::Mutex::new(None),
        #[cfg(target_os = "linux")]
        linux_forge: std::sync::Mutex::new(State::default()),
        selected_dependency_remaps: std::sync::Mutex::new(None),
        held_neoform_compile_jar: None,
        immutable_neoform_profile: false,
        verify_compilation_outputs: false,
        compiler_image_identity: None,
        #[cfg(target_os = "linux")]
        held_linux_prepared: None,
        #[cfg(target_os = "linux")]
        held_linux_dependencies: None,
        #[cfg(any(windows, target_os = "linux"))]
        compiler_image: None,
    }
}

#[cfg(target_os = "linux")]
#[test]
fn released_source_consumer_reuses_verified_archive_and_tree_without_project_outputs()
-> eyre::Result<()> {
    use crate::jar_build::local_dependency_cache::linux::LocalDependencyCache;
    use crate::jar_build::nfrt_launch_contract::local_dependency_linux_tests as model;
    let (_fixture, project) = schema4_project("1.20.2", "release")?;
    let temp = tempfile::tempdir()?;
    let input = model::prepared("source-view-model");
    let cancel = CancellationToken::new();
    let mut cache = LocalDependencyCache::begin(
        &Default::default(),
        &temp.path().join("cache"),
        model::key(&input),
        &cancel,
    )?;
    model::produce(&mut cache, &input, temp.path())?;
    let archive = cache.paths(&cancel)?.1;
    cache.release_producer();
    let plan = plan(project, temp.path())?;
    let mut context = test_execution_context(&plan);
    context.held_linux_dependencies = Some(&cache);
    let jar = named_source_output_report(
        &context,
        &archive,
        SourceOutputLayout::Jar,
        NamedSourceOrigin::HistoricalLocalCache,
    )?;
    assert_eq!(jar.output, archive);
    assert!(!plan.cache_dir.exists());
    let first = named_source_output_report(
        &context,
        &archive,
        SourceOutputLayout::Filetree,
        NamedSourceOrigin::HistoricalLocalCache,
    )?;
    let java = first.output.join("net/minecraft/Example.java");
    let before = (fs::read(&java)?, fs::metadata(&java)?.modified()?);
    let next = named_source_output_report(
        &context,
        &archive,
        SourceOutputLayout::Filetree,
        NamedSourceOrigin::HistoricalLocalCache,
    )?;
    assert_eq!(first.output, next.output);
    assert_eq!(first.source_payload_sha256, next.source_payload_sha256);
    assert_eq!(before, (fs::read(&java)?, fs::metadata(&java)?.modified()?));
    assert_eq!(first.sfm_compilation, "not_performed");
    let json = facet_json::to_string(&first)?;
    assert!(json.contains("\"historical_local_cache\""));
    assert!(json.contains("\"sources_archive\""));
    assert!(json.contains(&first.output.display().to_string()));
    assert!(!plan.cache_dir.exists());
    let outside = temp.path().join("foreign.jar");
    std::os::unix::fs::symlink(&archive, &outside)?;
    assert!(
        named_source_output_report(
            &context,
            &outside,
            SourceOutputLayout::Jar,
            NamedSourceOrigin::HistoricalLocalCache
        )
        .is_err()
    );
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(&java, fs::Permissions::from_mode(0o600))?;
    fs::write(&java, b"foreign edit")?;
    assert!(
        named_source_output_report(
            &context,
            &archive,
            SourceOutputLayout::Filetree,
            NamedSourceOrigin::HistoricalLocalCache
        )
        .is_err()
    );
    assert_eq!(fs::read(&java)?, b"foreign edit");
    context.cancellation_token.request_cancel("source test");
    assert!(
        named_source_output_report(
            &context,
            &archive,
            SourceOutputLayout::Jar,
            NamedSourceOrigin::HistoricalLocalCache
        )
        .is_err()
    );
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn released_source_consumer_rejects_unsafe_archive_without_extraction() -> eyre::Result<()> {
    use crate::jar_build::local_dependency_cache::linux::LocalDependencyCache;
    use crate::jar_build::nfrt_launch_contract::local_dependency_linux_tests as model;
    let (_fixture, project) = schema4_project("1.20.2", "release")?;
    let temp = tempfile::tempdir()?;
    let input = model::prepared("unsafe-source-view-model");
    let cancel = CancellationToken::new();
    let mut cache = LocalDependencyCache::begin(
        &Default::default(),
        &temp.path().join("cache"),
        model::key(&input),
        &cancel,
    )?;
    model::produce_with_source_entries(
        &mut cache,
        &input,
        temp.path(),
        &[("../escape.java", b"unsafe")],
    )?;
    let archive = cache.paths(&cancel)?.1;
    cache.release_producer();
    let plan = plan(project, temp.path())?;
    let mut context = test_execution_context(&plan);
    context.held_linux_dependencies = Some(&cache);
    for layout in [SourceOutputLayout::Jar, SourceOutputLayout::Filetree] {
        assert!(
            named_source_output_report(
                &context,
                &archive,
                layout,
                NamedSourceOrigin::HistoricalLocalCache
            )
            .is_err()
        );
    }
    assert!(
        !archive
            .parent()
            .unwrap()
            .join("source-filetree.json")
            .exists()
    );
    assert!(!temp.path().join("escape.java").exists());
    assert!(
        archive.exists(),
        "failed view preserves admitted model evidence"
    );
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn released_source_consumers_concurrently_publish_one_persistent_tree() -> eyre::Result<()> {
    use crate::jar_build::local_dependency_cache::linux::LocalDependencyCache;
    use crate::jar_build::nfrt_launch_contract::local_dependency_linux_tests as model;
    let (_fixture, project) = schema4_project("1.20.2", "release")?;
    let temp = tempfile::tempdir()?;
    let input = model::prepared("concurrent-source-view-model");
    let cancel = CancellationToken::new();
    let root = temp.path().join("cache");
    let mut producer =
        LocalDependencyCache::begin(&Default::default(), &root, model::key(&input), &cancel)?;
    model::produce(&mut producer, &input, temp.path())?;
    producer.release_producer();
    drop(producer);
    // Finish fallible setup before the barrier: failures cannot strand a peer.
    let mut readers = Vec::new();
    for _ in 0..2 {
        let mut cache =
            LocalDependencyCache::begin(&Default::default(), &root, model::key(&input), &cancel)?;
        let sources = cache.lookup(&input, &cancel)?.unwrap().1;
        cache.release_producer();
        readers.push((cache, sources));
    }
    let plan = plan(project, temp.path())?;
    let barrier = std::sync::Barrier::new(2);
    let results = std::thread::scope(|scope| {
        let tasks = readers
            .into_iter()
            .map(|(cache, sources)| {
                let plan = &plan;
                let barrier = &barrier;
                scope.spawn(move || {
                    let mut context = test_execution_context(plan);
                    context.held_linux_dependencies = Some(&cache);
                    barrier.wait();
                    named_source_output_report(
                        &context,
                        &sources,
                        SourceOutputLayout::Filetree,
                        NamedSourceOrigin::HistoricalLocalCache,
                    )
                })
            })
            .collect::<Vec<_>>();
        tasks
            .into_iter()
            .map(|task| task.join().unwrap())
            .collect::<eyre::Result<Vec<_>>>()
    })?;
    assert_eq!(results[0].output, results[1].output);
    assert_eq!(
        results[0].source_payload_sha256,
        results[1].source_payload_sha256
    );
    assert!(
        results[0]
            .output
            .join("net/minecraft/Example.java")
            .is_file()
    );
    assert!(!plan.cache_dir.exists());
    Ok(())
}
