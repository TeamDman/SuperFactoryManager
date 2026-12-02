use super::super::game_puppet_preview::game_puppet_preview_variant_observation::parse_game_puppet_preview_viewport;
use super::super::game_test::game_test_results::extract_number_between;
use crate::jar_build::GamePuppetKeepOpen;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::path::Path;

pub(in crate::jar_build::engine) fn extract_client_puppet_pass_count(
    output: &str,
) -> Option<usize> {
    extract_number_between(
        output,
        "SFM_CLIENT_PUPPET_TESTS_PASSED required=",
        " total=",
    )
}

pub(in crate::jar_build::engine) fn validate_game_puppet_completion(
    output: &str,
    launch_log: &Path,
    keep_open: GamePuppetKeepOpen,
) -> eyre::Result<()> {
    if output.contains("SFM_GAME_PUPPET_FAILED") {
        eyre::bail!(
            "runGameTestPreview reported a game puppet failure. See {}",
            launch_log.display()
        );
    }
    let completions = puppet_marker_fields(output, "SFM_GAME_PUPPET_COMPLETE");
    let successful_completion = completions.len() == 1
        && completions[0].get("failed") == Some(&"0")
        && completions[0]
            .get("total")
            .is_some_and(|total| total.parse::<NonZeroU32>().is_ok());
    if !successful_completion {
        eyre::bail!(
            "runGameTestPreview exited successfully but did not report successful puppet completion. See {}",
            launch_log.display()
        );
    }
    let retained = valid_retained_puppet_viewport(output, keep_open);
    if !output.contains("SFM_GAME_PUPPET_VIEWPORT_RESTORED") && !retained {
        eyre::bail!(
            "runGameTestPreview completed without proving viewport restoration or the requested final-scene hold. See {}",
            launch_log.display()
        );
    }
    tracing::info!(target: ENGINE_TRACE_TARGET,
        retained_viewport = retained,
        "Validated game puppet preview completion."
    );
    Ok(())
}

fn puppet_marker_fields<'a>(output: &'a str, marker: &str) -> Vec<BTreeMap<&'a str, &'a str>> {
    output
        .lines()
        .filter_map(|line| {
            let (_, fields) = line.split_once(marker)?;
            // A prefix such as COMPLETE_PENDING is not the terminal marker.
            if !fields.starts_with(char::is_whitespace) {
                return None;
            }
            Some(
                fields
                    .split_whitespace()
                    .filter_map(|field| field.split_once('='))
                    .collect(),
            )
        })
        .collect()
}

fn valid_retained_puppet_viewport(output: &str, keep_open: GamePuppetKeepOpen) -> bool {
    if matches!(keep_open, GamePuppetKeepOpen::None) {
        return false;
    }
    let retained = puppet_marker_fields(output, "SFM_GAME_PUPPET_VIEWPORT_RETAINED");
    if retained.len() != 1 {
        return false;
    }
    let fields = &retained[0];
    if fields
        .get("keep_open_seconds")
        .and_then(|value| value.parse::<i32>().ok())
        != Some(keep_open.property_seconds())
    {
        return false;
    }
    let Some(viewport) = parse_game_puppet_preview_viewport(fields) else {
        return false;
    };
    viewport.actual_window_width > 0
        && viewport.actual_window_height > 0
        && viewport.framebuffer_width > 0
        && viewport.framebuffer_height > 0
        && viewport.effective_gui_scale > 0
        && viewport.logical_width > 0
        && viewport.logical_height > 0
}
