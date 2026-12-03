use crate::jar_build::RunAction;
use crate::jar_build::RunKind;
use std::collections::BTreeMap;

pub(in crate::jar_build::engine) fn apply_client_automation_timing_properties(
    properties: &mut BTreeMap<String, String>,
    action: &RunAction,
) {
    match action {
        RunAction::ClientPuppet(options) => {
            properties.insert(
                "sfm.clientRun.keepOpenSeconds".to_string(),
                options.client_puppet_keep_open.property_seconds(),
            );
        }
        RunAction::GameTestPreview(options) => {
            properties.insert(
                "sfm.clientRun.keepOpenSeconds".to_string(),
                options.game_puppet_keep_open.property_seconds().to_string(),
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
    action: &RunAction,
) {
    let RunAction::GameTestPreview(options) = action else {
        return;
    };
    let Some(selection) = options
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
    action: &RunAction,
) {
    let RunAction::GameTestPreview(options) = action else {
        return;
    };
    let Some(game_test) = options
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
    action: &RunAction,
) {
    if let RunAction::GameTestPreview(options) = action {
        properties.insert(
            "sfm.gamePuppet.viewportSelection".to_string(),
            options.game_puppet_viewport_selection.clone(),
        );
    }
}

pub(in crate::jar_build::engine) fn apply_client_title_screen_property(
    properties: &mut BTreeMap<String, String>,
    action: &RunAction,
) {
    let RunAction::Client(options) = action else {
        return;
    };
    let Some(title_screen) = options.client_title_screen else {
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

pub(in crate::jar_build::engine) fn preview_program_args(action: &RunAction) -> Vec<String> {
    let RunAction::GameTestPreview(options) = action else {
        return Vec::new();
    };
    vec![
        "--width".to_string(),
        options.preview_width.to_string(),
        "--height".to_string(),
        options.preview_height.to_string(),
    ]
}
