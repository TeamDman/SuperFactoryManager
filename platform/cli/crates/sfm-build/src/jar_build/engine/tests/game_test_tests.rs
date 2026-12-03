use crate::jar_build::ClientPuppetOptions;
use crate::jar_build::ClientRunOptions;
use crate::jar_build::GameTestServerOptions;
use crate::jar_build::RunAction;
use crate::jar_build::RunKind;
use crate::jar_build::engine;
use crate::jar_build::engine::apply_game_test_filter_property;
use crate::jar_build::engine::clean_gametest_server_world;
use crate::jar_build::engine::extract_failed_gametest_names;
use crate::jar_build::engine::extract_sfm_game_test_names;
use crate::jar_build::engine::partition_game_test_candidates;
use crate::jar_build::engine::run_max_launch_attempts;
use std::collections::BTreeMap;
use std::fs;

#[test]
fn game_test_run_filter_sets_selection_property_for_game_test_runners() {
    let options = GameTestServerOptions {
        game_test_filter: Some(" wither_aggro_* ".to_string()),
        game_test_bisect: None,
    };
    let mut server_properties = BTreeMap::new();
    apply_game_test_filter_property(
        &mut server_properties,
        &RunAction::GameTestServer(options.clone()),
    );
    assert_eq!(
        server_properties
            .get("sfm.gametestSelection")
            .map(String::as_str),
        Some("wither_aggro_*")
    );

    let mut puppet_properties = BTreeMap::new();
    apply_game_test_filter_property(
        &mut puppet_properties,
        &RunAction::ClientPuppet(ClientPuppetOptions {
            game_test_filter: options.game_test_filter,
            ..Default::default()
        }),
    );
    assert_eq!(
        puppet_properties
            .get("sfm.gametestSelection")
            .map(String::as_str),
        Some("wither_aggro_*")
    );

    let mut client_properties = BTreeMap::new();
    apply_game_test_filter_property(
        &mut client_properties,
        &RunAction::Client(ClientRunOptions::default()),
    );
    assert!(!client_properties.contains_key("sfm.gametestSelection"));

    let mut blank_properties = BTreeMap::new();
    apply_game_test_filter_property(
        &mut blank_properties,
        &RunAction::GameTestServer(GameTestServerOptions {
            game_test_filter: Some("  ".to_string()),
            game_test_bisect: None,
        }),
    );
    assert!(!blank_properties.contains_key("sfm.gametestSelection"));
}

#[test]
fn private_gametest_serializes_mod_construction_only_on_1_20_1() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let session = temp.path().join("launches/session-test");
    let run = session.join("runGameTest");
    fs::create_dir_all(&run)?;
    let fml_config = run.join("config/fml.toml");
    engine::prepare_gametest_loader_config(&session, &run, "1.20.2")?;
    assert!(!fml_config.exists());
    engine::prepare_gametest_loader_config(&session, &run, "1.20.1")?;
    assert_eq!(fs::read(fml_config)?, b"maxThreads = 1\n");
    Ok(())
}

#[test]
fn headless_game_test_world_is_private_flat_and_preserves_slot_world() -> eyre::Result<()> {
    let temp = tempfile::tempdir()?;
    let slot = temp.path().join("slots/1");
    let old_world = slot.join("runGameTest/world");
    fs::create_dir_all(&old_world)?;
    fs::write(old_world.join("level.dat"), b"existing world")?;
    let old_game_test_world = slot.join("runGameTest/gametestserver");
    fs::create_dir(&old_game_test_world)?;
    fs::write(
        old_game_test_world.join("level.dat"),
        b"existing test world",
    )?;
    let session = slot.join("launches/session-test");
    let private_run = session.join("runGameTest");
    fs::create_dir_all(&private_run)?;

    clean_gametest_server_world(&session, &private_run)?;
    assert_eq!(
        fs::read(private_run.join("server.properties"))?,
        b"level-name=gametestserver\nlevel-type=minecraft\\:flat\n"
    );
    assert_eq!(fs::read(old_world.join("level.dat"))?, b"existing world");
    assert_eq!(
        fs::read(old_game_test_world.join("level.dat"))?,
        b"existing test world"
    );

    let private_world = private_run.join("gametestserver");
    fs::create_dir(&private_world)?;
    fs::write(private_world.join("level.dat"), b"new test world")?;
    clean_gametest_server_world(&session, &private_run)?;
    assert!(!private_world.exists());
    assert_eq!(fs::read(old_world.join("level.dat"))?, b"existing world");
    assert_eq!(
        fs::read(old_game_test_world.join("level.dat"))?,
        b"existing test world"
    );
    assert!(clean_gametest_server_world(&session, &slot.join("runGameTest")).is_err());
    Ok(())
}

#[test]
fn game_test_bisect_partitions_candidates_evenly() {
    let candidates = ["a", "b", "c", "d", "e"]
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();

    assert_eq!(
        partition_game_test_candidates(&candidates, 2),
        vec![
            vec!["a".to_string(), "b".to_string(), "c".to_string()],
            vec!["d".to_string(), "e".to_string()]
        ]
    );
    assert_eq!(
        partition_game_test_candidates(&candidates, 4),
        vec![
            vec!["a".to_string(), "b".to_string()],
            vec!["c".to_string()],
            vec!["d".to_string()],
            vec!["e".to_string()]
        ]
    );
}

#[test]
fn game_test_log_parsers_extract_selected_and_failed_names() {
    let unfiltered_output = "\
[12:00:00] [Server thread/INFO] [ca.teamdman.sfm/SFM]: Discovered SFM game test: move_1_stack
[12:00:00] [Server thread/INFO] [ca.teamdman.sfm/SFM]: Generated SFM game test: wither_aggro_does_not_break_tough_cable_facaded_as_bedrock_wall
[12:00:01] [Server thread/INFO] [minecraft/GameTestServer]: 1 required tests failed :(
[12:00:01] [Server thread/INFO] [minecraft/GameTestServer]: - wither_aggro_does_not_break_tough_cable_facaded_as_bedrock_wall
[12:00:01] [Server thread/INFO] [minecraft/GameTestServer]: ====================================
";

    assert_eq!(
        extract_sfm_game_test_names(unfiltered_output),
        vec![
            "move_1_stack".to_string(),
            "wither_aggro_does_not_break_tough_cable_facaded_as_bedrock_wall".to_string()
        ]
    );
    assert_eq!(
        extract_failed_gametest_names(unfiltered_output),
        vec!["wither_aggro_does_not_break_tough_cable_facaded_as_bedrock_wall".to_string()]
    );

    let filtered_output = "\
[12:00:00] [Server thread/INFO] [ca.teamdman.sfm/SFM]: Discovered SFM game test: move_1_stack
[12:00:00] [Server thread/INFO] [ca.teamdman.sfm/SFM]: Generated SFM game test: wither_aggro_does_not_break_tough_cable_facaded_as_bedrock_wall
[12:00:00] [Server thread/INFO] [ca.teamdman.sfm/SFM]: Selected SFM game test: sfm:wither_aggro_does_not_break_tough_cable_facaded_as_bedrock_wall
[12:00:01] [Server thread/INFO] [minecraft/GameTestServer]: 1 required tests failed :(
[12:00:01] [Server thread/INFO] [minecraft/GameTestServer]: - wither_aggro_does_not_break_tough_cable_facaded_as_bedrock_wall
[12:00:01] [Server thread/INFO] [minecraft/GameTestServer]: ====================================
";

    assert_eq!(
        extract_sfm_game_test_names(filtered_output),
        vec!["wither_aggro_does_not_break_tough_cable_facaded_as_bedrock_wall".to_string()]
    );
}

#[test]
fn game_test_server_runs_keep_retry_attempts_for_bisect_consistency() {
    assert_eq!(run_max_launch_attempts(RunKind::GameTestServer), 3);
    assert_eq!(run_max_launch_attempts(RunKind::ClientPuppet), 1);
    assert_eq!(run_max_launch_attempts(RunKind::Client), 1);
}
