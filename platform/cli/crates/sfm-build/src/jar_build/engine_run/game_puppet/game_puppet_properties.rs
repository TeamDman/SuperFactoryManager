use crate::jar_build::RunKind;
use crate::jar_build::RunOptions;
use std::collections::BTreeMap;

pub(in crate::jar_build::engine) fn apply_client_automation_timing_properties(
    properties: &mut BTreeMap<String, String>,
    kind: RunKind,
    run_options: &RunOptions,
) {
    match kind {
        RunKind::ClientPuppet => {
            properties.insert(
                "sfm.clientRun.keepOpenSeconds".to_string(),
                run_options.client_puppet_keep_open.property_seconds(),
            );
        }
        RunKind::GameTestPreview => {
            properties.insert(
                "sfm.clientRun.keepOpenSeconds".to_string(),
                run_options
                    .game_puppet_keep_open
                    .property_seconds()
                    .to_string(),
            );
            properties.insert(
                "sfm.clientRun.titleExitSeconds".to_string(),
                "1".to_string(),
            );
        }
        _ => {}
    }
}

pub(in crate::jar_build::engine) fn apply_game_puppet_filter_property(
    properties: &mut BTreeMap<String, String>,
    kind: RunKind,
    run_options: &RunOptions,
) {
    if !matches!(kind, RunKind::GameTestPreview) {
        return;
    }
    let Some(selection) = run_options
        .game_puppet_filter
        .as_deref()
        .map(str::trim)
        .filter(|selection| !selection.is_empty())
    else {
        return;
    };
    properties.insert("sfm.gamePuppetSelection".to_string(), selection.to_string());
}

pub(in crate::jar_build::engine) fn apply_game_puppet_game_test_property(
    properties: &mut BTreeMap<String, String>,
    kind: RunKind,
    run_options: &RunOptions,
) {
    if !matches!(kind, RunKind::GameTestPreview) {
        return;
    }
    let Some(game_test) = run_options
        .game_puppet_game_test
        .as_deref()
        .map(str::trim)
        .filter(|game_test| !game_test.is_empty())
    else {
        return;
    };
    properties.insert("sfm.gamePuppet.gameTest".to_string(), game_test.to_string());
}

pub(in crate::jar_build::engine::engine_run) fn apply_game_puppet_viewport_selection_property(
    properties: &mut BTreeMap<String, String>,
    kind: RunKind,
    run_options: &RunOptions,
) {
    if matches!(kind, RunKind::GameTestPreview) {
        properties.insert(
            "sfm.gamePuppet.viewportSelection".to_string(),
            run_options.game_puppet_viewport_selection.clone(),
        );
    }
}

pub(in crate::jar_build::engine) fn apply_client_title_screen_property(
    properties: &mut BTreeMap<String, String>,
    kind: RunKind,
    run_options: &RunOptions,
) {
    if !matches!(kind, RunKind::Client) {
        return;
    }
    let Some(title_screen) = run_options.client_title_screen else {
        return;
    };
    properties.insert(
        "sfm.clientRun.titleScreen".to_string(),
        title_screen.property_value().to_string(),
    );
}

pub(in crate::jar_build::engine) fn apply_client_projection_key_property(
    properties: &mut BTreeMap<String, String>,
    kind: RunKind,
    projection_key: Option<&str>,
) {
    if !matches!(
        kind,
        RunKind::Client | RunKind::ClientPuppet | RunKind::GameTestPreview
    ) {
        return;
    }
    if let Some(key) = projection_key.filter(|key| !key.is_empty()) {
        properties.insert("sfm.clientRun.projectionKey".to_string(), key.to_string());
    }
}

pub(in crate::jar_build::engine) fn preview_program_args(
    kind: RunKind,
    run_options: &RunOptions,
) -> Vec<String> {
    if !matches!(kind, RunKind::GameTestPreview) {
        return Vec::new();
    }
    vec![
        "--width".to_string(),
        run_options.preview_width.to_string(),
        "--height".to_string(),
        run_options.preview_height.to_string(),
    ]
}
