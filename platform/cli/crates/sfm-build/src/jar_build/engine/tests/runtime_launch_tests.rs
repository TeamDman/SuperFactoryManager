use super::fixtures::minimal_plan_for_paths;
use super::fixtures::test_build_options;
use crate::artifact_lock::ArtifactLock;
use crate::cancellation::CancellationToken;
use crate::jar_build;
use crate::jar_build::Parallelism;
use crate::jar_build::engine;
use crate::jar_build::engine::BuildMode;
use crate::jar_build::engine::BuildPlan;
use crate::jar_build::engine::ExecutionContext;
use crate::jar_build::engine::RunKind;
use crate::jar_build::engine::RunOptions;
use crate::jar_build::engine::build_cache_lock_path;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;

#[test]
fn live_launches_release_build_lock_after_snapshot_without_requiring_hotswap() {
    for kind in [
        RunKind::Client,
        RunKind::GameTestPreview,
        RunKind::Server,
        RunKind::ClientSmoke,
        RunKind::GameTestServer,
        RunKind::Data,
    ] {
        assert!(engine::releases_build_cache_lock_before_launch(
            kind,
            &RunOptions::default()
        ));
    }
    assert!(!engine::releases_build_cache_lock_before_launch(
        RunKind::Test,
        &RunOptions::default()
    ));
}

#[test]
fn real_prepared_run_dry_run_never_builds_or_publishes_or_claims_runtime_data() -> eyre::Result<()>
{
    assert_prepared_run_is_plan_only(false)
}

#[test]
fn real_prepared_projection_run_dry_run_never_builds_or_publishes_or_claims_runtime_data()
-> eyre::Result<()> {
    assert_prepared_run_is_plan_only(true)
}

fn assert_prepared_run_is_plan_only(projection_route: bool) -> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let minecraft = dunce::canonicalize(fixture.path())?;
    let cache = minecraft.join("build/sfm-toolchain/native-project/dry-run-fixture");
    fs::create_dir_all(cache.join("state"))?;
    let latest = cache.join("state/latest-successful-build.json");
    fs::write(&latest, b"unchanged previous successful receipt")?;
    let data = minecraft.join("build/sfm-runtime/slots/1/run");
    fs::create_dir_all(data.join("saves/world"))?;
    fs::write(data.join("options.txt"), b"retained options")?;
    fs::write(
        data.join("saves/world/session.lock"),
        b"retained native world lock",
    )?;
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = minecraft.clone();
    plan.cache_dir = cache.clone();
    plan.state_dir = cache.join("state");
    let mut options = test_build_options(Parallelism::Sequential);
    options.mode = BuildMode::Build;
    options.dry_run = true;
    // A late dry-run branch would fail at this producer lock before any external
    // compiler could be launched, making this a safe real-orchestration fixture.
    let _producer = ArtifactLock::acquire(build_cache_lock_path(&plan), "held fixture producer")?;
    let run_options = RunOptions::default();
    let cancellation = CancellationToken::new();
    if projection_route {
        let result = engine::execute_prepared_projection_operation(
            &options,
            "fixture/1.19.2",
            engine::ProjectionOperation::Run(RunKind::Client, &run_options),
            &cancellation,
            plan,
        )?;
        assert!(result.is_some());
    } else {
        engine::execute_prepared_run_target(
            &options,
            RunKind::Client,
            &run_options,
            plan,
            &cancellation,
        )?;
    }
    assert_eq!(fs::read(&latest)?, b"unchanged previous successful receipt");
    assert!(!cache.join("project").exists());
    assert!(!cache.join("build-snapshots").exists());
    assert!(
        !minecraft
            .join("build/sfm-runtime/slots/1/.sfm-owners")
            .exists()
    );
    assert!(
        !minecraft
            .join("build/sfm-runtime/slots/1/launches")
            .exists()
    );
    assert_eq!(fs::read(data.join("options.txt"))?, b"retained options");
    assert_eq!(
        fs::read(data.join("saves/world/session.lock"))?,
        b"retained native world lock"
    );
    Ok(())
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Two live-session sentinel fixture covers copy ownership, producer release and retained user data together."
)]
fn runtime_launch_inputs_are_owned_before_producer_release_and_survive_next_build()
-> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let plan = launch_input_fixture_plan(&root)?;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    let inputs = [
        "run/forge-dev.jar",
        "run/neoforge.jar",
        "run/client-extra.jar",
        "dependencies/copied.jar",
        "run/mcp-mappings/fields.csv",
        "project/run-refmap-remap.srg",
        "run/natives/example.dll",
    ];
    let data = root.join("build/sfm-runtime/slots/1/run");
    fs::create_dir_all(data.join("saves/world"))?;
    fs::write(data.join("options.txt"), b"retained options")?;
    fs::write(data.join("saves/world/session.lock"), b"native world lock")?;
    let control = root.join("control-cli.exe");
    fs::write(&control, b"first control executable")?;
    let mut first_capture = BTreeMap::new();
    for number in 1..=2 {
        let mut producer = Some(ArtifactLock::acquire(
            build_cache_lock_path(&plan),
            "fixture producer",
        )?);
        for relative in inputs {
            let path = plan.cache_dir.join(relative);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, format!("build {number}: {relative}"))?;
        }
        if number == 2 {
            fs::write(&control, b"second control executable")?;
        }
        let session = root.join(format!(
            "build/sfm-runtime/slots/{number}/launches/session-{number}"
        ));
        fs::create_dir_all(session.join("mod"))?;
        fs::write(
            session.join("mod/classes.sentinel"),
            b"successful mod snapshot",
        )?;
        let mut captured = BTreeMap::new();
        let mut budget = (0, 0);
        let mappings = plan.cache_dir.join("run/mcp-mappings");
        let owned = engine::capture_mutable_launch_input(
            &context,
            &session,
            &mappings,
            &mut captured,
            false,
            &mut budget,
        )?;
        assert!(owned.is_dir());
        let captured_control = engine::capture_mutable_launch_input(
            &context,
            &session,
            &control,
            &mut captured,
            true,
            &mut budget,
        )?;
        assert!(captured_control.starts_with(&session));
        let mut args = vec![
            format!(
                "-cp={}",
                inputs[..4]
                    .iter()
                    .map(|name| plan.cache_dir.join(name).display().to_string())
                    .collect::<Vec<_>>()
                    .join(if cfg!(windows) { ";" } else { ":" })
            ),
            format!(
                "-Dmixin.env.refMapRemappingFile={}",
                plan.cache_dir.join(inputs[5]).display()
            ),
            format!(
                "-Djava.library.path={}",
                plan.cache_dir.join("run/natives").display()
            ),
        ];
        let mut env = BTreeMap::from([
            ("MAPPINGS".to_owned(), mappings.display().to_string()),
            (
                "LD_LIBRARY_PATH".to_owned(),
                plan.cache_dir.join("run/natives").display().to_string(),
            ),
        ]);
        engine::rewrite_owned_launch_values(
            &context,
            &session,
            &mut args,
            &mut env,
            &mut captured,
            &mut budget,
        )?;
        assert!(
            args.iter()
                .chain(env.values())
                .all(|value| !value.contains(&plan.cache_dir.display().to_string()))
        );
        engine::release_launch_preparation_lock(
            RunKind::Client,
            &RunOptions::default(),
            &mut producer,
        );
        assert!(producer.is_none());
        // A new compile producer can own the same cache while this session's
        // inputs and persistent game data are still in use.
        let concurrent = ArtifactLock::try_acquire(build_cache_lock_path(&plan), "next build")?;
        assert!(concurrent.is_some());
        drop(concurrent);
        if number == 1 {
            first_capture = captured;
        } else {
            assert_eq!(fs::read(captured_control)?, b"second control executable");
            assert_eq!(
                fs::read(owned.join("fields.csv"))?,
                b"build 2: run/mcp-mappings/fields.csv"
            );
        }
        assert_eq!(
            fs::read(session.join("mod/classes.sentinel"))?,
            b"successful mod snapshot"
        );
    }
    for (source, owned) in &first_capture {
        if source.is_dir() {
            assert_eq!(
                fs::read(owned.join(if source.ends_with("natives") {
                    "example.dll"
                } else {
                    "fields.csv"
                }))?,
                if source.ends_with("natives") {
                    b"build 1: run/natives/example.dll".as_slice()
                } else {
                    b"build 1: run/mcp-mappings/fields.csv".as_slice()
                }
            );
        } else if source == &control {
            assert_eq!(fs::read(owned)?, b"first control executable");
        } else {
            let relative = source
                .strip_prefix(&plan.cache_dir)?
                .to_string_lossy()
                .replace('\\', "/");
            assert_eq!(fs::read(owned)?, format!("build 1: {relative}").as_bytes());
        }
    }
    assert_eq!(fs::read(data.join("options.txt"))?, b"retained options");
    assert_eq!(
        fs::read(data.join("saves/world/session.lock"))?,
        b"native world lock"
    );
    Ok(())
}

fn launch_input_fixture_plan(root: &Path) -> eyre::Result<BuildPlan> {
    let mut plan = minimal_plan_for_paths();
    plan.minecraft_dir = root.to_owned();
    plan.cache_dir = root.join("build/sfm-toolchain/native-project/launch-input-fixture");
    plan.state_dir = plan.cache_dir.join("state");
    fs::create_dir_all(&plan.state_dir)?;
    Ok(plan)
}

#[test]
fn runtime_launch_input_rewrite_preserves_distinct_same_prefix_paths() -> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let plan = launch_input_fixture_plan(&root)?;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    let session = root.join("session");
    fs::create_dir(&session)?;
    let jar = plan.cache_dir.join("foo.jar");
    let sibling = plan.cache_dir.join("foo.jar.extra");
    fs::write(&jar, b"jar")?;
    fs::write(&sibling, b"distinct sibling")?;
    let mut captured = BTreeMap::new();
    let mut budget = (0, 0);
    engine::capture_mutable_launch_input(
        &context,
        &session,
        &jar,
        &mut captured,
        false,
        &mut budget,
    )?;
    let mut args = vec![format!("-Dfirst={};{}", jar.display(), sibling.display())];
    engine::rewrite_owned_launch_values(
        &context,
        &session,
        &mut args,
        &mut BTreeMap::new(),
        &mut captured,
        &mut budget,
    )?;
    assert_eq!(captured.len(), 2);
    assert_eq!(
        fs::read(captured.get(&sibling).unwrap())?,
        b"distinct sibling"
    );
    assert!(!args[0].contains("foo.jar.extra.extra"));
    assert!(!args[0].contains(&plan.cache_dir.display().to_string()));
    let mappings = plan.cache_dir.join("mappings");
    let mappings_next = plan.cache_dir.join("mappings-next");
    for directory in [&mappings, &mappings_next] {
        fs::create_dir(directory)?;
        fs::write(
            directory.join("fields.csv"),
            directory.file_name().unwrap().to_string_lossy().as_bytes(),
        )?;
    }
    engine::capture_mutable_launch_input(
        &context,
        &session,
        &mappings,
        &mut captured,
        false,
        &mut budget,
    )?;
    let mut args = vec![format!("-Dmapping={}", mappings_next.display())];
    engine::rewrite_owned_launch_values(
        &context,
        &session,
        &mut args,
        &mut BTreeMap::new(),
        &mut captured,
        &mut budget,
    )?;
    assert_eq!(
        fs::read(captured.get(&mappings_next).unwrap().join("fields.csv"))?,
        b"mappings-next"
    );
    #[cfg(windows)]
    {
        let mut args = vec![
            format!("-Dalternate={}", jar.display())
                .replace('\\', "/")
                .to_ascii_uppercase(),
        ];
        engine::rewrite_owned_launch_values(
            &context,
            &session,
            &mut args,
            &mut BTreeMap::new(),
            &mut captured,
            &mut budget,
        )?;
        assert_eq!(
            args[0],
            format!("-DALTERNATE={}", captured.get(&jar).unwrap().display())
        );
    };
    Ok(())
}

#[test]
fn runtime_launch_input_bounds_and_unresolved_paths_fail_closed() -> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let plan = launch_input_fixture_plan(&root)?;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    let session = root.join("session");
    fs::create_dir(&session)?;
    let large = plan.cache_dir.join("too-large.jar");
    fs::File::create(&large)?.set_len(1024 * 1024 * 1024 + 1)?;
    let mut captured = BTreeMap::new();
    drop(
        engine::capture_mutable_launch_input(
            &context,
            &session,
            &large,
            &mut captured,
            false,
            &mut (0, 0),
        )
        .unwrap_err(),
    );
    assert!(captured.is_empty());
    let unpinned = root.join("unbound.jar");
    fs::write(&unpinned, b"not a pinned shared artifact")?;
    drop(
        engine::capture_mutable_launch_input(
            &context,
            &session,
            &unpinned,
            &mut captured,
            false,
            &mut (0, 0),
        )
        .unwrap_err(),
    );
    let mut args = vec![format!(
        "-Dmissing={}",
        plan.cache_dir.join("missing.jar").display()
    )];
    assert!(
        engine::rewrite_owned_launch_values(
            &context,
            &session,
            &mut args,
            &mut BTreeMap::new(),
            &mut captured,
            &mut (0, 0)
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn runtime_owned_log_consumers_ignore_a_later_sessions_console() -> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let first = root.join("build/sfm-runtime/slots/1/launches/session-first/run/console.log");
    let second = root.join("build/sfm-runtime/slots/2/launches/session-second/run/console.log");
    for path in [&first, &second] {
        fs::create_dir_all(path.parent().unwrap())?;
    }
    fs::write(&first, b"first attempt: Test failed: sfm:original_target")?;
    fs::write(
        &second,
        b"later unrelated session: All 999 required tests passed :)",
    )?;
    let latest = root.join("build/sfm-toolchain/run/game-test/latest-session.json");
    fs::create_dir_all(latest.parent().unwrap())?;
    fs::write(
        &latest,
        format!("later session now points to {}", second.display()),
    )?;
    let (text, saved) = engine::read_owned_game_test_bisect_log(&first, 1, "baseline")?;
    assert_eq!(text.as_bytes(), fs::read(&first)?);
    assert_eq!(fs::read(&saved)?, fs::read(&first)?);
    assert!(saved.starts_with(first.parent().unwrap()));
    engine::publish_owned_preview_console(&first, &root)?;
    assert_eq!(
        fs::read(jar_build::projection_preview_artifact_root(&root).join("console.log"))?,
        fs::read(&first)?
    );
    assert_ne!(fs::read(&first)?, fs::read(&second)?);
    assert!(fs::read_to_string(latest)?.contains(&second.display().to_string()));
    Ok(())
}

#[cfg(windows)]
#[test]
fn runtime_launch_long_dependency_and_directory_capture_preserves_exact_bytes() -> eyre::Result<()>
{
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let plan = launch_input_fixture_plan(&root)?;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    let session = root.join("session");
    fs::create_dir(&session)?;
    let dependency = plan
        .cache_dir
        .join("dependencies")
        .join(format!("{}.jar", "d".repeat(180)));
    fs::create_dir_all(dependency.parent().unwrap())?;
    fs::write(&dependency, b"long owned dependency")?;
    let directory = plan.cache_dir.join("run/native-inputs");
    let relative = PathBuf::from("a".repeat(96))
        .join("b".repeat(96))
        .join("example.dll");
    fs::create_dir_all(directory.join(&relative).parent().unwrap())?;
    fs::write(directory.join(&relative), b"long nested native input")?;
    let mut captured = BTreeMap::new();
    let mut budget = (0, 0);
    for source in [&dependency, &directory] {
        let target = engine::capture_mutable_launch_input(
            &context,
            &session,
            source,
            &mut captured,
            false,
            &mut budget,
        )?;
        assert_eq!(
            fs::read(if source == &directory {
                target.join(&relative)
            } else {
                target
            })?,
            if source == &directory {
                b"long nested native input".as_slice()
            } else {
                b"long owned dependency".as_slice()
            }
        );
    }
    let canonical = dunce::canonicalize(&dependency)?;
    assert_ne!(canonical, dependency);
    let target = captured.get(&canonical).unwrap();
    for spelling in [dependency.clone(), canonical.clone()] {
        let value = format!("-Dlibrary=\"{}\"", spelling.display());
        assert_eq!(
            engine::rewrite_captured_launch_value(&value, &captured),
            format!("-Dlibrary=\"{}\"", target.display())
        );
    }
    Ok(())
}

#[cfg(windows)]
#[test]
fn runtime_launch_long_cache_parser_and_rewriter_admit_both_prefix_forms() -> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let mut plan = launch_input_fixture_plan(&root)?;
    plan.cache_dir = root
        .join("long-cache")
        .join("a".repeat(112))
        .join("b".repeat(112));
    plan.state_dir = plan.cache_dir.join("state");
    fs::create_dir_all(&plan.state_dir)?;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    let source = plan.cache_dir.join("library.jar");
    fs::write(&source, b"long cache library")?;
    let cache = dunce::canonicalize(&plan.cache_dir)?;
    let canonical = dunce::canonicalize(&source)?;
    assert_ne!(cache, plan.cache_dir);
    let session = root.join("session");
    fs::create_dir(&session)?;
    let mut captured = BTreeMap::new();
    let mut budget = (0, 0);
    let target = engine::capture_mutable_launch_input(
        &context,
        &session,
        &source,
        &mut captured,
        false,
        &mut budget,
    )?;
    for spelling in [&source, &canonical] {
        let value = format!("-Dpath={}", spelling.display());
        let admitted = engine::cache_path_in_launch_value(&value, &cache)?.unwrap();
        assert_eq!(dunce::canonicalize(admitted)?, canonical);
        let mut args = vec![value];
        engine::rewrite_owned_launch_values(
            &context,
            &session,
            &mut args,
            &mut BTreeMap::new(),
            &mut captured,
            &mut budget,
        )?;
        assert_eq!(args[0], format!("-Dpath={}", target.display()));
    }
    let mut sibling = plan.cache_dir.clone().into_os_string();
    sibling.push("-sibling/library.jar");
    assert!(
        engine::cache_path_in_launch_value(
            &format!("-Dpath={}", PathBuf::from(sibling).display()),
            &cache
        )?
        .is_none()
    );
    Ok(())
}

#[cfg(windows)]
#[test]
fn runtime_launch_rewrite_consumes_complete_prefix_and_keeps_unc_authority() -> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let source = root
        .join("source")
        .join("a".repeat(112))
        .join("b".repeat(112))
        .join("input.jar");
    let target = root
        .join("target")
        .join("c".repeat(112))
        .join("d".repeat(112))
        .join("captured.jar");
    for path in [&source, &target] {
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, b"fixture")?;
    }
    let canonical_source = dunce::canonicalize(&source)?;
    let canonical_target = dunce::canonicalize(&target)?;
    for spelling in [&source, &canonical_source] {
        for destination in [&target, &canonical_target] {
            assert_eq!(
                engine::replace_launch_path(
                    &format!("-Dpath={}", spelling.display()),
                    &canonical_source,
                    destination
                ),
                format!("-Dpath={}", destination.display())
            );
        }
    }
    let unc = Path::new(r"\\server\share\Owned\file.jar");
    assert!(engine::launch_authority_matches(
        unc,
        r"\\?\UNC\server\share\Owned\file.jar"
    ));
    assert!(!engine::launch_authority_matches(
        unc,
        r"\\?\UNC\SERVER\share\Owned\file.jar"
    ));
    assert!(!engine::launch_authority_matches(
        unc,
        r"\\other\share\Owned\file.jar"
    ));
    Ok(())
}

#[cfg(windows)]
#[test]
fn runtime_launch_forbidden_gradle_roots_reject_long_descendants() -> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let plan = launch_input_fixture_plan(&root)?;
    let forbidden = root
        .join("build/classes")
        .join("a".repeat(112))
        .join("b".repeat(112))
        .join("input.jar");
    fs::create_dir_all(forbidden.parent().unwrap())?;
    fs::write(&forbidden, b"synthetic forbidden Gradle output")?;
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    assert!(
        context
            .assert_allowed_input(&forbidden)
            .unwrap_err()
            .to_string()
            .contains("forbidden Gradle output")
    );
    let sibling = root.join("build/classes-sibling/input.jar");
    fs::create_dir_all(sibling.parent().unwrap())?;
    fs::write(&sibling, b"allowed synthetic sibling")?;
    context.assert_allowed_input(&sibling)?;
    Ok(())
}

#[cfg(windows)]
#[test]
fn runtime_launch_cache_parser_rejects_unc_aliases_and_unrewritable_embeddings() -> eyre::Result<()>
{
    let cache = Path::new(r"\\server\share\cache");
    for value in [
        r"-Dpath=\\SERVER\share\cache\input.jar",
        r"-Dpath=\\?\UNC\server\SHARE\cache\input.jar",
    ] {
        assert!(
            engine::cache_path_in_launch_value(value, cache)
                .unwrap_err()
                .to_string()
                .contains("authority spelling")
        );
    }
    assert!(
        engine::cache_path_in_launch_value(r"-Dpath=\\other\share\cache\input.jar", cache)?
            .is_none()
    );
    assert!(
        engine::cache_path_in_launch_value(
            r"-Dpath=file:/C:/Owned/cache/input.jar",
            Path::new(r"C:\Owned\cache")
        )
        .unwrap_err()
        .to_string()
        .contains("token boundary")
    );
    Ok(())
}

#[cfg(windows)]
#[test]
fn runtime_launch_exempts_held_shared_roots_in_mod_classes_and_classpath() -> eyre::Result<()> {
    let fixture = tempfile::tempdir()?;
    let root = dunce::canonicalize(fixture.path())?;
    let plan = launch_input_fixture_plan(&root)?;
    let shared_classes = plan
        .cache_dir
        .join("build-snapshots/snapshot-1/project/classes");
    let shared_resources = plan
        .cache_dir
        .join("build-snapshots/snapshot-1/project/staged-resources");
    let mutable_jar = plan.cache_dir.join("project/extra.jar");
    fs::create_dir_all(&shared_classes)?;
    fs::create_dir_all(&shared_resources)?;
    fs::create_dir_all(mutable_jar.parent().unwrap())?;
    fs::write(&mutable_jar, b"mutable jar")?;
    let shared_classes = dunce::canonicalize(&shared_classes)?;
    let shared_resources = dunce::canonicalize(&shared_resources)?;
    let exempt = vec![shared_resources.clone(), shared_classes.clone()];
    let context = ExecutionContext::new(&plan, CancellationToken::new())?;
    let session = root.join("session");
    fs::create_dir(&session)?;
    let mut captured = BTreeMap::new();
    let mut budget = (0, 0);
    let mod_classes = format!(
        "sfm%%{};sfm%%{}",
        shared_resources.display(),
        shared_classes.display()
    );
    let mut env = BTreeMap::from([("MOD_CLASSES".to_owned(), mod_classes.clone())]);
    let mut args = vec![format!(
        "{};{}",
        shared_classes.display(),
        mutable_jar.display()
    )];
    engine::rewrite_owned_launch_values_with_shared_roots(
        &context,
        &session,
        &mut args,
        &mut env,
        &mut captured,
        &mut budget,
        &exempt,
    )?;
    assert_eq!(env["MOD_CLASSES"], mod_classes);
    assert!(args[0].starts_with(&format!("{};", shared_classes.display())));
    assert!(!args[0].contains(&mutable_jar.display().to_string()));
    assert_eq!(captured.len(), 1);
    Ok(())
}
