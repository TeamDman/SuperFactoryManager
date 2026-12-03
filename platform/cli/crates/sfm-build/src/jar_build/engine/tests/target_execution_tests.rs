#[cfg(windows)]
use super::fixtures::catalog_release_packaging_resource_context;
use super::fixtures::minimal_plan_for_paths;
use super::fixtures::test_build_request;
use super::fixtures::test_cancellation_token;
use super::fixtures::test_worktree_target;
use crate::artifact_lock::ArtifactLock;
use crate::cancellation::CancellationToken;
use crate::jar_build::Parallelism;
use crate::jar_build::engine;
use crate::jar_build::engine::BuildProjectIdentity;
use crate::jar_build::engine::acquire_build_cache_lock;
use crate::jar_build::engine::build_cache_lock_path;
use crate::jar_build::engine::execute_targets_parallel;
use crate::jar_build::engine::execute_targets_parallel_with_cancellation;
use std::fs;
#[cfg(windows)]
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering as AtomicOrdering;
use std::sync::mpsc::sync_channel;
use std::thread;
use std::time::Duration;
use std::time::Instant;

#[test]
fn build_cache_lock_acquires_when_uncontended() {
    let test_dir = tempfile::Builder::new()
        .prefix("sfm-build-cache-lock-")
        .tempdir()
        .expect("test temp dir should be created");
    let mut plan = minimal_plan_for_paths();
    plan.cache_dir = test_dir.path().join("sfm-toolchain");
    let options = test_build_request(Parallelism::Sequential);

    let lock = acquire_build_cache_lock(
        options.build.execution.wait_for_build_lock,
        &plan,
        "test build",
    )
    .expect("uncontended build cache lock should acquire");

    assert_eq!(lock.path(), build_cache_lock_path(&plan).as_path());
    assert!(build_cache_lock_path(&plan).is_file());
    drop(lock);
}

#[test]
fn build_cache_lock_fails_fast_when_contended() {
    let test_dir = tempfile::Builder::new()
        .prefix("sfm-build-cache-lock-contended-")
        .tempdir()
        .expect("test temp dir should be created");
    let mut plan = minimal_plan_for_paths();
    plan.cache_dir = test_dir.path().join("sfm-toolchain");
    let options = test_build_request(Parallelism::Sequential);
    let held_lock =
        ArtifactLock::acquire(build_cache_lock_path(&plan), "held build cache").expect("held lock");

    let error = acquire_build_cache_lock(
        options.build.execution.wait_for_build_lock,
        &plan,
        "test build",
    )
    .expect_err("contended build cache lock should fail fast");
    let message = error.to_string();

    assert!(message.contains("SFM build cache for branch 1.19.2 is already locked"));
    assert!(message.contains("--wait-for-build-lock"));
    drop(held_lock);
}

#[test]
fn build_cache_lock_waits_when_requested() {
    let test_dir = tempfile::Builder::new()
        .prefix("sfm-build-cache-lock-wait-")
        .tempdir()
        .expect("test temp dir should be created");
    let mut plan = minimal_plan_for_paths();
    plan.cache_dir = test_dir.path().join("sfm-toolchain");
    let mut options = test_build_request(Parallelism::Sequential);
    options.build.execution.wait_for_build_lock = true;
    let held_lock =
        ArtifactLock::acquire(build_cache_lock_path(&plan), "held build cache").expect("held lock");
    let release_thread = thread::spawn(move || {
        thread::sleep(Duration::from_millis(40));
        drop(held_lock);
    });

    let started = Instant::now();
    let lock = acquire_build_cache_lock(
        options.build.execution.wait_for_build_lock,
        &plan,
        "test build",
    )
    .expect("wait mode should acquire after held lock drops");

    assert!(started.elapsed() >= Duration::from_millis(30));
    drop(lock);
    release_thread.join().expect("release thread should finish");
}

#[test]
fn parallel_targets_return_plans_in_input_order() {
    let fixture = tempfile::tempdir().unwrap();
    let first_root = fixture.path().join("first");
    let second_root = fixture.path().join("second");
    for root in [&first_root, &second_root] {
        fs::create_dir_all(root.join("cache")).unwrap();
        fs::write(root.join("cache/console.log"), b"1 warning\n").unwrap();
    }
    let (second_finished, await_second) = sync_channel(1);
    let await_second = Mutex::new(await_second);
    let options = test_build_request(Parallelism::Parallel { limit: 2 });
    let cancellation_token = test_cancellation_token();
    let targets = vec![
        test_worktree_target("1.19.2", first_root.to_str().unwrap()),
        test_worktree_target("1.20.1", second_root.to_str().unwrap()),
    ];

    let summary = execute_targets_parallel(
        &options.targets.batch,
        targets,
        "test_parallel_targets",
        2,
        &cancellation_token,
        |target, _cancellation_token| {
            let mut plan = minimal_plan_for_paths();
            // Report generation scans this directory. Never inherit the
            // serialization fixture's example developer-cache path.
            plan.cache_dir = target.worktree_path.join("cache");
            plan.branch_name = Some(target.branch.clone());
            plan.identity = BuildProjectIdentity::Worktree {
                branch: target.branch.clone(),
                root: target.worktree_path.as_path().to_path_buf(),
            };
            if target.branch.as_ref() == "1.19.2" {
                await_second
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(10))
                    .expect("second target must prepare its plan before the first returns");
            } else {
                second_finished.send(()).unwrap();
            }
            Ok(plan)
        },
    )
    .expect("parallel execution should succeed");

    let branches = summary
        .plans
        .iter()
        .map(|plan| plan.branch_name.as_ref().expect("legacy branch").as_ref())
        .collect::<Vec<_>>();
    assert_eq!(branches, vec!["1.19.2", "1.20.1"]);
    assert_eq!(summary.reports.len(), 2);
    assert!(
        summary
            .reports
            .iter()
            .all(|report| report.warning_count == 1)
    );
}

#[test]
fn parallel_targets_stop_starting_after_cancellation() {
    let fixture = tempfile::tempdir().unwrap();
    let options = test_build_request(Parallelism::Parallel { limit: 1 });
    let targets = vec![
        test_worktree_target("1.19.2", fixture.path().join("first").to_str().unwrap()),
        test_worktree_target("1.20.1", fixture.path().join("second").to_str().unwrap()),
    ];
    let started = Arc::new(AtomicUsize::new(0));
    let cancellation_token = CancellationToken::new();
    let execute_cancellation_token = cancellation_token.clone();
    let execute_started = Arc::clone(&started);

    let error = execute_targets_parallel_with_cancellation(
        &options.targets.batch,
        targets,
        "test_parallel_cancelled_targets",
        1,
        move |target, _cancellation_token| {
            execute_started.fetch_add(1, AtomicOrdering::Relaxed);
            let mut plan = minimal_plan_for_paths();
            plan.cache_dir = target.worktree_path.join("cache");
            plan.branch_name = Some(target.branch.clone());
            plan.identity = BuildProjectIdentity::Worktree {
                branch: target.branch.clone(),
                root: target.worktree_path.as_path().to_path_buf(),
            };
            execute_cancellation_token.request_cancel("Operation cancelled by Ctrl+C");
            Ok(plan)
        },
        &cancellation_token,
    )
    .expect_err("parallel execution should report cancellation");

    assert_eq!(started.load(AtomicOrdering::Relaxed), 1);
    assert!(error.to_string().contains("Operation cancelled by Ctrl+C"));
}

#[cfg(windows)]
#[test]
fn cache_reset_accepts_long_child_of_short_cache_without_prefix_mismatch() {
    use std::os::windows::ffi::OsStrExt as _;

    let temporary = tempfile::tempdir().unwrap();
    let mut cache = dunce::canonicalize(temporary.path()).unwrap().join("cache");
    while cache.as_os_str().encode_wide().count() < 210 {
        cache = cache.join("cache-root-segment");
    }
    fs::create_dir_all(&cache).unwrap();
    assert!(cache.as_os_str().encode_wide().count() < 260);
    let mut output = cache.join("project/generated-src/antlr/main");
    while output.as_os_str().encode_wide().count() < 300 {
        output = output.join("generated-source-segment");
    }
    fs::create_dir_all(&output).unwrap();
    let stale = output.join("stale.txt");
    fs::write(&stale, "owned generated output").unwrap();
    assert_ne!(
        engine::canonicalize_lenient(&cache)
            .unwrap()
            .components()
            .next(),
        engine::canonicalize_lenient(&output)
            .unwrap()
            .components()
            .next(),
    );
    engine::reset_cache_directory(&cache, &output).unwrap();
    assert!(output.is_dir());
    assert!(!stale.exists());
    let missing = output.join("not-created-yet");
    engine::reset_cache_directory(&cache, &missing).unwrap();
    assert!(missing.is_dir());
}

#[test]
fn cache_reset_refuses_external_existing_and_missing_targets() {
    let temporary = tempfile::tempdir().unwrap();
    let cache = temporary.path().join("cache");
    let outside = temporary.path().join("cache-neighbour");
    fs::create_dir_all(&cache).unwrap();
    fs::create_dir_all(&outside).unwrap();
    let sentinel = outside.join("keep.txt");
    fs::write(&sentinel, "not owned by this cache").unwrap();
    assert!(engine::reset_cache_directory(&cache, &outside).is_err());
    assert!(engine::reset_cache_directory(&cache, &cache.join("../cache-neighbour")).is_err());
    assert!(engine::reset_cache_directory(&cache, &outside.join("missing")).is_err());
    assert_eq!(
        fs::read_to_string(sentinel).unwrap(),
        "not owned by this cache"
    );
    assert!(!outside.join("missing").exists());
}

#[cfg(unix)]
#[test]
fn cache_reset_refuses_outward_directory_symlinks() {
    let temporary = tempfile::tempdir().unwrap();
    let cache = temporary.path().join("cache");
    let outside = temporary.path().join("outside");
    fs::create_dir_all(&cache).unwrap();
    fs::create_dir_all(&outside).unwrap();
    let sentinel = outside.join("keep.txt");
    fs::write(&sentinel, "external data").unwrap();
    let link = cache.join("alias");
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    assert!(engine::reset_cache_directory(&cache, &link).is_err());
    assert!(engine::reset_cache_directory(&cache, &link.join("missing")).is_err());
    assert_eq!(fs::read_to_string(sentinel).unwrap(), "external data");
}

#[cfg(windows)]
#[test]
fn forge_build_hold_release_invalidates_path_only_library_cache() -> eyre::Result<()> {
    let plan = minimal_plan_for_paths();
    let context = catalog_release_packaging_resource_context(&plan);
    *context.minecraft_libraries_cache.lock().unwrap() =
        Some(vec![PathBuf::from("synthetic-old-library.jar")]);
    let mut holds = engine::ForgeBuildHolds::default();
    holds.release_prelaunch_input_owners(&context)?;
    assert!(context.minecraft_libraries_cache.lock().unwrap().is_none());
    Ok(())
}

#[cfg(windows)]
#[test]
fn held_forge_sdk_image_reuses_hold_and_rechecks_membership() -> eyre::Result<()> {
    let owner = tempfile::tempdir()?;
    let home = owner.path().join("synthetic-sdk");
    for directory in ["bin", "lib", "conf"] {
        fs::create_dir_all(home.join(directory))?;
    }
    fs::write(home.join("bin/java.exe"), b"synthetic java")?;
    fs::write(home.join("lib/modules"), b"synthetic modules")?;
    let mut plan = minimal_plan_for_paths();
    plan.java.home = Some(home.clone());
    plan.java.execution_identity = Some("synthetic-sdk-identity".to_owned());
    let context = catalog_release_packaging_resource_context(&plan);
    let first = context.held_forge_sdk_image()?;
    let second = context.held_forge_sdk_image()?;
    assert!(
        Arc::ptr_eq(&first, &second),
        "one context must retain one SDK image"
    );
    fs::write(home.join("conf/new-selected-input.cfg"), b"new input")?;
    let error = context.held_forge_sdk_image().unwrap_err();
    assert!(
        format!("{error:#}").contains("SDK image gained a selected entry"),
        "{error:#}"
    );
    Ok(())
}

#[test]
fn missing_cache_requirement_survives_target_reports() -> eyre::Result<()> {
    for parallelism in [Parallelism::Sequential, Parallelism::Parallel { limit: 2 }] {
        let options = test_build_request(parallelism);
        let Err(error) = engine::execute_targets(
            &options.targets.batch,
            vec![test_worktree_target("1.19.2", "fixture")],
            "cache-selection-fixture",
            &CancellationToken::new(),
            |_, _| Err(engine::CacheHomeRequired.into()),
        ) else {
            eyre::bail!("cache selection failure must propagate");
        };
        assert!(error.downcast_ref::<engine::CacheHomeRequired>().is_some());
    }
    Ok(())
}
