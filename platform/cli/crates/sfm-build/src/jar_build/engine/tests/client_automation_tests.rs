use super::fixtures::catalog_release_packaging_fixture_plan;
use super::fixtures::minimal_plan_for_paths;
use crate::jar_build::ClientPuppetKeepOpen;
use crate::jar_build::ClientPuppetOptions;
use crate::jar_build::ClientRunOptions;
use crate::jar_build::ClientTitleScreen;
use crate::jar_build::GamePuppetKeepOpen;
use crate::jar_build::GamePuppetPreviewOptions;
use crate::jar_build::RunAction;
use crate::jar_build::engine::RunKind;
use crate::jar_build::engine::apply_client_automation_timing_properties;
use crate::jar_build::engine::apply_client_projection_key_property;
use crate::jar_build::engine::apply_client_title_screen_property;
use crate::jar_build::engine::apply_game_puppet_filter_property;
use crate::jar_build::engine::apply_game_puppet_game_test_property;
use crate::jar_build::engine::extract_client_puppet_failure;
use crate::jar_build::engine::extract_client_puppet_pass_count;
use crate::jar_build::engine::game_puppet_preview_source_identity;
use crate::jar_build::engine::prepare_catalog_identity;
use crate::jar_build::engine::prepare_client_automation_options;
use crate::jar_build::engine::preview_program_args;
use crate::jar_build::engine::preview_runtime_owns_capture_options;
use crate::jar_build::engine::set_minecraft_option;
use crate::jar_build::engine::validate_game_puppet_completion;
use crate::source_projection::catalog_owned_project::test_fixture::Fixture;
use crate::source_projection::core_inputs::CORE_ROOT;
use crate::source_projection::core_release_project_role_fixtures::projected_test_lock;
use crate::source_projection::native_project_target::NATIVE_DEPENDENCY_PROFILE;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

#[test]
fn extracts_client_puppet_pass_and_failure_markers() {
    assert_eq!(
        extract_client_puppet_pass_count(
            "[Render thread/INFO]: SFM_CLIENT_PUPPET_TESTS_PASSED required=206 total=206"
        ),
        Some(206)
    );

    let failure = extract_client_puppet_failure(
        "[Render thread/INFO]: SFM_CLIENT_PUPPET_TESTS_FAILED required_failed=7 optional_failed=1 required=190 total=191",
    )
    .expect("failure marker should parse");

    assert_eq!(failure.required_failed, 7);
    assert_eq!(failure.optional_failed, 1);
    assert_eq!(failure.required_count, 190);
    assert_eq!(failure.total_count, 191);
}

#[test]
fn set_minecraft_option_replaces_or_appends_option() {
    let existing = "version:3700\nonboardAccessibility:true\nnarrator:0\n";
    assert_eq!(
        set_minecraft_option(existing, "onboardAccessibility", "false"),
        "version:3700\nonboardAccessibility:false\nnarrator:0\n"
    );
    assert_eq!(
        set_minecraft_option("version:3700\n", "onboardAccessibility", "false"),
        "version:3700\nonboardAccessibility:false\n"
    );
    assert_eq!(
        set_minecraft_option("pauseOnLostFocus:true\n", "pauseOnLostFocus", "false"),
        "pauseOnLostFocus:false\n"
    );
}

#[test]
fn client_automation_options_disable_onboarding_and_focus_pause() {
    let test_dir = tempfile::Builder::new()
        .prefix("sfm-client-options-")
        .tempdir()
        .expect("test temp dir should be created");
    let minecraft_dir = test_dir.path().join("minecraft");
    let puppet_dir = minecraft_dir.join("runClientPuppet");
    fs::create_dir_all(&puppet_dir).expect("create puppet run dir");
    let options_path = puppet_dir.join("options.txt");
    fs::write(
        &options_path,
        "version:3955\nonboardAccessibility:true\npauseOnLostFocus:true\n",
    )
    .expect("write existing options");

    let prepared = prepare_client_automation_options(
        &minecraft_dir,
        &puppet_dir,
        &RunAction::ClientPuppet(ClientPuppetOptions::default()),
        false,
    )
    .expect("prepare client puppet options");

    assert_eq!(prepared, Some(options_path.clone()));
    let updated = fs::read_to_string(&options_path).expect("read updated options");
    assert!(updated.contains("onboardAccessibility:false\n"));
    assert!(updated.contains("narrator:0\n"));
    assert!(updated.contains("pauseOnLostFocus:false\n"));
    assert!(updated.contains("enableVsync:false\n"));
    assert!(updated.contains("maxFps:260\n"));
    assert!(updated.contains("tutorialStep:none\n"));

    let client_dir = minecraft_dir.join("runClient");
    fs::create_dir_all(&client_dir).expect("create client run dir");
    let untouched = prepare_client_automation_options(
        &minecraft_dir,
        &client_dir,
        &RunAction::Client(ClientRunOptions::default()),
        false,
    )
    .expect("skip regular client options");
    assert_eq!(untouched, None);
    assert!(!client_dir.join("options.txt").exists());
}

#[test]
fn game_puppet_options_set_the_requested_master_volume() {
    let test_dir = tempfile::Builder::new()
        .prefix("sfm-game-puppet-options-")
        .tempdir()
        .expect("test temp dir should be created");
    let minecraft_dir = test_dir.path().join("minecraft");
    let puppet_dir = minecraft_dir.join("runGameTestPreview");
    fs::create_dir_all(&puppet_dir).expect("create puppet run dir");
    let options_path = puppet_dir.join("options.txt");
    fs::write(&options_path, "soundCategory_master:0.25\n").expect("write existing options");

    prepare_client_automation_options(
        &minecraft_dir,
        &puppet_dir,
        &RunAction::GameTestPreview(GamePuppetPreviewOptions {
            game_puppet_mute: true,
            ..Default::default()
        }),
        false,
    )
    .expect("prepare muted puppet options");
    let muted = fs::read_to_string(&options_path).expect("read muted options");
    assert!(muted.contains("soundCategory_master:0.0\n"));

    prepare_client_automation_options(
        &minecraft_dir,
        &puppet_dir,
        &RunAction::GameTestPreview(GamePuppetPreviewOptions {
            game_puppet_mute: false,
            ..Default::default()
        }),
        false,
    )
    .expect("prepare unmuted puppet options");
    let unmuted = fs::read_to_string(&options_path).expect("read unmuted options");
    assert!(unmuted.contains("soundCategory_master:1.0\n"));
}

#[test]
fn preview_runtime_option_ownership_requires_the_exact_selected_development_lease() {
    assert!(preview_runtime_owns_capture_options(
        RunKind::GameTestPreview,
        "1.19.2",
        true,
        true,
    ));
    assert!(preview_runtime_owns_capture_options(
        RunKind::GameTestPreview,
        "1.21.1",
        true,
        true,
    ));
    for (kind, version, development, selected_lease) in [
        (RunKind::GameTestPreview, "1.19.2", false, true),
        (RunKind::GameTestPreview, "1.19.4", true, true),
        (RunKind::GameTestPreview, "1.19.2", true, false),
        (RunKind::GameTestPreview, "1.21.1", true, false),
        (RunKind::GameTestPreview, "1.21.1", false, true),
        (RunKind::ClientSmoke, "1.19.2", true, true),
        (RunKind::ClientPuppet, "1.19.2", true, true),
        (RunKind::Client, "1.19.2", true, true),
        (RunKind::GameTestServer, "1.19.2", true, true),
    ] {
        assert!(
            !preview_runtime_owns_capture_options(kind, version, development, selected_lease),
            "{kind:?} {version} development={development} selected_lease={selected_lease}"
        );
    }
}

#[test]
fn preview_runtime_lease_preserves_capture_options_and_legacy_runs_keep_overrides() {
    let test_dir = tempfile::tempdir().expect("create options fixture");
    let minecraft_dir = test_dir.path().join("minecraft");
    for (index, (action, runtime_owns_options, preserve)) in [
        (
            RunAction::GameTestPreview(GamePuppetPreviewOptions {
                game_puppet_mute: true,
                ..Default::default()
            }),
            true,
            true,
        ),
        (
            RunAction::GameTestPreview(GamePuppetPreviewOptions {
                game_puppet_mute: true,
                ..Default::default()
            }),
            false,
            false,
        ),
        (RunAction::ClientSmoke { solo: false }, true, false),
        (
            RunAction::ClientPuppet(ClientPuppetOptions::default()),
            true,
            false,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let working_dir = minecraft_dir.join(format!("run-{index}"));
        fs::create_dir_all(&working_dir).expect("create options run dir");
        let options = working_dir.join("options.txt");
        fs::write(
            &options,
            "version:3955\npauseOnLostFocus:true\nenableVsync:true\nmaxFps:73\nunrelated:keep-me\nsoundCategory_master:0.25\n",
        )
        .expect("write inherited options");
        assert_eq!(
            prepare_client_automation_options(
                &minecraft_dir,
                &working_dir,
                &action,
                runtime_owns_options,
            )
            .expect("prepare client options"),
            Some(options.clone())
        );
        let updated = fs::read_to_string(&options).expect("read prepared options");
        for (key, value) in if preserve {
            [
                ("pauseOnLostFocus", "true"),
                ("enableVsync", "true"),
                ("maxFps", "73"),
            ]
        } else {
            [
                ("pauseOnLostFocus", "false"),
                ("enableVsync", "false"),
                ("maxFps", "260"),
            ]
        } {
            let expected = format!("{key}:{value}");
            assert!(updated.lines().any(|line| line == expected));
        }
        assert!(updated.contains("unrelated:keep-me\n"));
        assert!(updated.contains("onboardAccessibility:false\n"));
        assert!(updated.contains("narrator:0\n"));
        assert!(updated.contains("tutorialStep:none\n"));
        if matches!(action, RunAction::GameTestPreview(_)) {
            assert!(updated.contains("soundCategory_master:0.0\n"));
        } else {
            assert!(updated.contains("soundCategory_master:0.25\n"));
        }
    }
}

#[test]
fn preview_runtime_lease_does_not_seed_absent_capture_options() {
    let test_dir = tempfile::tempdir().expect("create options fixture");
    let minecraft_dir = test_dir.path().join("minecraft");
    let working_dir = minecraft_dir.join("runGameTestPreview");
    fs::create_dir_all(&working_dir).expect("create preview run dir");
    let options = working_dir.join("options.txt");
    fs::write(&options, "unrelated:keep-me\n").expect("write inherited options");
    prepare_client_automation_options(
        &minecraft_dir,
        &working_dir,
        &RunAction::GameTestPreview(GamePuppetPreviewOptions::default()),
        true,
    )
    .expect("prepare leased preview options");
    let updated = fs::read_to_string(&options).expect("read preview options");
    for key in ["pauseOnLostFocus", "enableVsync", "maxFps"] {
        let prefix = format!("{key}:");
        assert!(!updated.lines().any(|line| line.starts_with(&prefix)));
    }
    assert!(updated.contains("unrelated:keep-me\n"));
}

#[test]
fn game_puppet_preview_uses_its_own_selection_property_and_viewport() {
    let action = RunAction::GameTestPreview(GamePuppetPreviewOptions {
        game_puppet_filter: Some(" move_1_stack_direct_walkthrough ".to_string()),
        game_puppet_game_test: Some(" move_1_stack_direct ".to_string()),
        preview_width: 1600,
        preview_height: 900,
        ..Default::default()
    });
    let mut preview_properties = BTreeMap::new();
    apply_game_puppet_filter_property(&mut preview_properties, &action);
    assert_eq!(
        preview_properties
            .get("sfm.gamePuppetSelection")
            .map(String::as_str),
        Some("move_1_stack_direct_walkthrough")
    );
    apply_game_puppet_game_test_property(&mut preview_properties, &action);
    assert_eq!(
        preview_properties
            .get("sfm.gamePuppet.gameTest")
            .map(String::as_str),
        Some("move_1_stack_direct")
    );
    assert_eq!(
        preview_program_args(&action),
        vec![
            "--width".to_string(),
            "1600".to_string(),
            "--height".to_string(),
            "900".to_string(),
        ]
    );

    let mut client_puppet_properties = BTreeMap::new();
    apply_game_puppet_filter_property(
        &mut client_puppet_properties,
        &RunAction::ClientPuppet(ClientPuppetOptions::default()),
    );
    assert!(!client_puppet_properties.contains_key("sfm.gamePuppetSelection"));
    apply_game_puppet_game_test_property(
        &mut client_puppet_properties,
        &RunAction::ClientPuppet(ClientPuppetOptions::default()),
    );
    assert!(!client_puppet_properties.contains_key("sfm.gamePuppet.gameTest"));
    assert_eq!(
        preview_program_args(&RunAction::ClientPuppet(ClientPuppetOptions::default())).len(),
        0
    );
}

#[test]
fn game_puppet_completion_requires_an_explicit_success_marker() {
    let launch_log = Path::new("preview-launch.log");
    validate_game_puppet_completion(
        "SFM_GAME_PUPPET_COMPLETE failed=0 total=1\nSFM_GAME_PUPPET_VIEWPORT_RESTORED actual_width=1280 actual_height=720",
        launch_log,
        GamePuppetKeepOpen::None,
    )
    .unwrap();
    assert!(validate_game_puppet_completion(
        "SFM_GAME_PUPPET_FAILED puppet=example action=capture error=timeout\nSFM_GAME_PUPPET_COMPLETE failed=1 total=1",
        launch_log,
        GamePuppetKeepOpen::None,
    )
    .is_err());
    assert!(
        validate_game_puppet_completion(
            "ordinary client exit",
            launch_log,
            GamePuppetKeepOpen::None
        )
        .is_err()
    );
}

#[test]
fn game_puppet_hold_requires_complete_assertions_and_matching_explicit_viewport_evidence() {
    let launch_log = Path::new("held-preview.log");
    let complete = "SFM_GAME_PUPPET_COMPLETE failed=0 total=2";
    let viewport = "SFM_GAME_PUPPET_VIEWPORT_RETAINED keep_open_seconds=-1 variant=1920x1080@3 actual_width=1920 actual_height=1080 framebuffer_width=1920 framebuffer_height=1080 requested_gui_scale=3 effective_gui_scale=3 logical_width=640 logical_height=360";
    let held = format!(
        "SFM_GAME_PUPPET_SUCCEEDED puppet=last\n{complete}\n{viewport}\nSFM_GAME_PUPPET_KEEP_FINAL_WORLD_OPEN"
    );
    validate_game_puppet_completion(&held, launch_log, GamePuppetKeepOpen::Forever).unwrap();
    assert!(validate_game_puppet_completion(&held, launch_log, GamePuppetKeepOpen::None).is_err());
    assert!(
        validate_game_puppet_completion(
            &held,
            launch_log,
            GamePuppetKeepOpen::Countdown { seconds: 5 }
        )
        .is_err()
    );
    let countdown = held.replace("keep_open_seconds=-1", "keep_open_seconds=5");
    validate_game_puppet_completion(
        &countdown,
        launch_log,
        GamePuppetKeepOpen::Countdown { seconds: 5 },
    )
    .unwrap();
    validate_game_puppet_completion(
        &format!(
            "{countdown}\nSFM_GAME_PUPPET_VIEWPORT_RESTORED actual_width=1280 actual_height=720"
        ),
        launch_log,
        GamePuppetKeepOpen::Countdown { seconds: 5 },
    )
    .unwrap();
    for invalid in [
        held.replace(complete, "SFM_GAME_PUPPET_SUCCEEDED puppet=last"),
        held.replace("failed=0", "failed=1"),
        held.replace("total=2", "total=0"),
        held.replace("COMPLETE failed", "COMPLETE_PENDING failed"),
        held.replace("effective_gui_scale=3", "effective_gui_scale=0"),
        held.replace("logical_width=640", "logical_width=unknown"),
        format!("{held}\n{complete}"),
        format!("{held}\nSFM_GAME_PUPPET_FAILED puppet=earlier error=assertion"),
        format!("{held}\n{viewport}"),
    ] {
        assert!(
            validate_game_puppet_completion(&invalid, launch_log, GamePuppetKeepOpen::Forever)
                .is_err(),
            "accepted invalid held output: {invalid}"
        );
    }
}

#[test]
fn client_automation_timing_sets_expected_properties() {
    let mut default_properties = BTreeMap::new();
    apply_client_automation_timing_properties(
        &mut default_properties,
        &RunAction::ClientPuppet(ClientPuppetOptions::default()),
    );
    assert_eq!(
        default_properties
            .get("sfm.clientRun.keepOpenSeconds")
            .map(String::as_str),
        Some("25")
    );

    let mut forever_properties = BTreeMap::new();
    apply_client_automation_timing_properties(
        &mut forever_properties,
        &RunAction::ClientPuppet(ClientPuppetOptions {
            client_puppet_keep_open: ClientPuppetKeepOpen::Forever,
            ..Default::default()
        }),
    );
    assert_eq!(
        forever_properties
            .get("sfm.clientRun.keepOpenSeconds")
            .map(String::as_str),
        Some("-1")
    );

    let mut preview_properties = BTreeMap::new();
    apply_client_automation_timing_properties(
        &mut preview_properties,
        &RunAction::GameTestPreview(GamePuppetPreviewOptions::default()),
    );
    assert_eq!(
        preview_properties
            .get("sfm.clientRun.keepOpenSeconds")
            .map(String::as_str),
        Some("0")
    );
    assert_eq!(
        preview_properties
            .get("sfm.clientRun.titleExitSeconds")
            .map(String::as_str),
        Some("1")
    );

    let mut preview_hold_properties = BTreeMap::new();
    apply_client_automation_timing_properties(
        &mut preview_hold_properties,
        &RunAction::GameTestPreview(GamePuppetPreviewOptions {
            game_puppet_keep_open: GamePuppetKeepOpen::Countdown { seconds: 300 },
            ..Default::default()
        }),
    );
    assert_eq!(
        preview_hold_properties
            .get("sfm.clientRun.keepOpenSeconds")
            .map(String::as_str),
        Some("300")
    );
    assert_eq!(
        preview_hold_properties
            .get("sfm.clientRun.titleExitSeconds")
            .map(String::as_str),
        Some("1")
    );

    let mut client_properties = BTreeMap::new();
    apply_client_automation_timing_properties(
        &mut client_properties,
        &RunAction::Client(ClientRunOptions::default()),
    );
    assert!(!client_properties.contains_key("sfm.clientRun.keepOpenSeconds"));
}

#[test]
fn game_puppet_launch_timeout_keeps_the_watchdog_unless_held_forever() {
    assert_eq!(
        RunAction::GameTestPreview(GamePuppetPreviewOptions::default()).launch_timeout(),
        Some(Duration::from_mins(15))
    );
    assert_eq!(
        RunAction::GameTestPreview(GamePuppetPreviewOptions {
            game_puppet_keep_open: GamePuppetKeepOpen::Countdown { seconds: 300 },
            ..Default::default()
        })
        .launch_timeout(),
        Some(Duration::from_mins(20))
    );
    assert_eq!(
        RunAction::GameTestPreview(GamePuppetPreviewOptions {
            game_puppet_keep_open: GamePuppetKeepOpen::Forever,
            ..Default::default()
        })
        .launch_timeout(),
        None
    );
}

#[test]
fn client_title_screen_sets_title_screen_property() {
    let action = RunAction::Client(ClientRunOptions {
        client_title_screen: Some(ClientTitleScreen::InputDiag),
        ..Default::default()
    });
    let mut client_properties = BTreeMap::new();
    apply_client_title_screen_property(&mut client_properties, &action);
    assert_eq!(
        client_properties
            .get("sfm.clientRun.titleScreen")
            .map(String::as_str),
        Some("input-diag")
    );

    let mut smoke_properties = BTreeMap::new();
    apply_client_title_screen_property(
        &mut smoke_properties,
        &RunAction::ClientSmoke { solo: false },
    );
    assert!(!smoke_properties.contains_key("sfm.clientRun.titleScreen"));

    let mut disabled_properties = BTreeMap::new();
    apply_client_title_screen_property(
        &mut disabled_properties,
        &RunAction::Client(ClientRunOptions::default()),
    );
    assert!(!disabled_properties.contains_key("sfm.clientRun.titleScreen"));
}

#[test]
fn projected_client_title_uses_exact_key_only_for_graphical_runs() {
    let key = "sfm-dev/mc-1.21.1";
    let mut properties = BTreeMap::new();
    apply_client_projection_key_property(&mut properties, RunKind::Client, Some(key));
    assert_eq!(
        properties
            .get("sfm.clientRun.projectionKey")
            .map(String::as_str),
        Some(key)
    );
    properties.clear();
    apply_client_projection_key_property(&mut properties, RunKind::GameTestPreview, Some(key));
    assert_eq!(
        properties
            .get("sfm.clientRun.projectionKey")
            .map(String::as_str),
        Some(key)
    );
    properties.clear();
    apply_client_projection_key_property(&mut properties, RunKind::Client, None);
    assert!(properties.is_empty());
    apply_client_projection_key_property(&mut properties, RunKind::GameTestServer, Some(key));
    assert!(properties.is_empty());
}

#[test]
fn graphical_client_runs_use_relaxed_program_timing() {
    assert_eq!(RunKind::Client.game_test_max_program_run_millis(), "1000");
    assert_eq!(
        RunKind::ClientSmoke.game_test_max_program_run_millis(),
        "1000"
    );
    assert_eq!(
        RunKind::ClientPuppet.game_test_max_program_run_millis(),
        "1000"
    );
    assert_eq!(
        RunKind::GameTestServer.game_test_max_program_run_millis(),
        "150"
    );
    assert_eq!(RunKind::Server.game_test_max_program_run_millis(), "150");
}

#[test]
fn puppet_preview_fingerprint_uses_selected_release_ownership_without_flat_sources()
-> eyre::Result<()> {
    let (fixture, mut plan) = catalog_release_packaging_fixture_plan("1.19.2", "release")?;
    plan.lockfile_path = plan.minecraft_dir.join("sfm-toolchain.lock.json");
    let legacy_root = fixture.repository().join("platform/minecraft/src");
    assert!(!legacy_root.exists());
    let initial = game_puppet_preview_source_identity(&plan)?.source_fingerprint;

    fs::create_dir_all(&legacy_root)?;
    fs::write(
        legacy_root.join("Unselected.java"),
        b"class Unselected {}\n",
    )?;
    assert_eq!(
        game_puppet_preview_source_identity(&plan)?.source_fingerprint,
        initial,
        "a catalog launch must not fingerprint the unrelated legacy source tree"
    );
    let selected = fixture
        .repository()
        .join(CORE_ROOT)
        .join("src/main/java/Shared.java");
    let mut bytes = fs::read(&selected)?;
    bytes.extend_from_slice(b"// selected input changed\n");
    fs::write(selected, bytes)?;
    drop(game_puppet_preview_source_identity(&plan).unwrap_err());
    Ok(())
}

#[test]
fn puppet_preview_fingerprint_tracks_development_rendering_and_rejects_stale_owner()
-> eyre::Result<()> {
    let mut fixture = Fixture::new_for_target("1.19.2");
    fixture.set_project_file_for(
        "1.19.2",
        "sfm-toolchain.lock.json",
        "sfm-toolchain.lock.json",
        projected_test_lock("1.19.2", 4),
        false,
    )?;
    let key = Fixture::key(0, "dev");
    let mut plan = minimal_plan_for_paths();
    fixture.publish(&key);
    plan.identity = prepare_catalog_identity(
        fixture.collect(&key)?.check_current()?,
        NATIVE_DEPENDENCY_PROFILE,
    )?;
    plan.minecraft_dir = plan.identity.minecraft_dir();
    plan.lockfile_path = plan.minecraft_dir.join("sfm-toolchain.lock.json");
    assert!(!fixture.repository().join("platform/minecraft/src").exists());
    let initial = game_puppet_preview_source_identity(&plan)?.source_fingerprint;

    let selected = fixture
        .repository()
        .join(CORE_ROOT)
        .join("src/main/java/Shared.java");
    let mut bytes = fs::read(&selected)?;
    bytes.extend_from_slice(b"// changed rendered development source\n");
    fs::write(selected, bytes)?;
    drop(game_puppet_preview_source_identity(&plan).unwrap_err());
    fixture.publish(&key);
    plan.identity = prepare_catalog_identity(
        fixture.collect(&key)?.check_current()?,
        NATIVE_DEPENDENCY_PROFILE,
    )?;
    assert_ne!(
        game_puppet_preview_source_identity(&plan)?.source_fingerprint,
        initial,
        "the same projection with changed selected rendering needs a new fingerprint"
    );
    Ok(())
}
