use super::game_puppet_preview_camera::parse_game_puppet_preview_camera;
use super::game_puppet_preview_variant_observation::GamePuppetPreviewVariantObservation;
use super::game_puppet_preview_variant_observation::parse_game_puppet_preview_viewport;
use crate::jar_build::engine::GamePuppetPreviewCamera;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, Default)]
pub(super) struct GamePuppetPreviewCaptureMetadata {
    pub(super) puppet: Option<String>,
    pub(super) variant: Option<String>,
    pub(super) capture: Option<String>,
    pub(super) figure_number: Option<u32>,
    pub(super) camera: Option<GamePuppetPreviewCamera>,
    pub(super) screen: Option<String>,
    pub(super) hud_hidden: Option<bool>,
    pub(super) viewport: Option<GamePuppetPreviewVariantObservation>,
}

pub(super) fn parse_game_puppet_capture_metadata(
    launch_output: &str,
) -> BTreeMap<String, GamePuppetPreviewCaptureMetadata> {
    let mut captures = BTreeMap::new();
    for line in launch_output
        .lines()
        .filter(|line| line.contains("SFM_GAME_PUPPET_CAPTURE_QUEUED"))
    {
        let fields = line
            .split_whitespace()
            .filter_map(|field| field.split_once('='))
            .collect::<BTreeMap<_, _>>();
        let Some(file) = fields.get("file").filter(|file| {
            Path::new(file)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        }) else {
            continue;
        };
        let metadata = GamePuppetPreviewCaptureMetadata {
            puppet: fields.get("puppet").map(|value| (*value).to_string()),
            variant: fields.get("variant").map(|value| (*value).to_string()),
            capture: fields.get("capture").map(|value| (*value).to_string()),
            figure_number: fields
                .get("figure")
                .and_then(|value| value.parse::<u32>().ok())
                .filter(|value| *value > 0),
            camera: parse_game_puppet_preview_camera(&fields),
            screen: fields
                .get("screen")
                .filter(|screen| !screen.is_empty())
                .map(|screen| (*screen).to_string()),
            hud_hidden: fields.get("hud_hidden").and_then(|value| match *value {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            }),
            viewport: parse_game_puppet_preview_viewport(&fields),
        };
        captures.insert((*file).to_string(), metadata);
    }
    captures
}

#[cfg(test)]
mod tests {
    use super::parse_game_puppet_capture_metadata;

    #[test]
    fn capture_metadata_is_read_from_the_structured_client_marker() {
        let metadata = parse_game_puppet_capture_metadata(
            "SFM_GAME_PUPPET_CAPTURE_QUEUED puppet=move_1_stack_direct_walkthrough variant=1280x720@auto capture=overview-00 file=move_1_stack_direct_walkthrough__overview-00.png figure=1 actual_width=1280 actual_height=720 framebuffer_width=1280 framebuffer_height=720 requested_gui_scale=auto effective_gui_scale=3 logical_width=427 logical_height=240 camera_x=7.5 camera_y=-52.5 camera_z=0.5 camera_yaw=90.0 camera_pitch=35.5 screen=world hud_hidden=true",
        );
        let capture = metadata
            .get("move_1_stack_direct_walkthrough__overview-00.png")
            .expect("capture metadata should be indexed by emitted file");
        let camera = capture
            .camera
            .as_ref()
            .expect("camera pose should be recorded");
        assert!((camera.x - 7.5).abs() < f64::EPSILON);
        assert!((camera.y + 52.5).abs() < f64::EPSILON);
        assert!((camera.yaw - 90.0).abs() < f64::EPSILON);
        assert_eq!(capture.figure_number, Some(1));
        assert_eq!(capture.screen.as_deref(), Some("world"));
        assert_eq!(capture.hud_hidden, Some(true));
        assert_eq!(capture.variant.as_deref(), Some("1280x720@auto"));
        assert_eq!(
            capture
                .viewport
                .as_ref()
                .map(|viewport| viewport.logical_width),
            Some(427)
        );
    }

    #[test]
    fn held_capture_viewport_is_not_replaced_by_restored_launch_dimensions() {
        let metadata = parse_game_puppet_capture_metadata(
            "SFM_GAME_PUPPET_CAPTURE_QUEUED puppet=title_screen variant=2000x2000@4 capture=held file=held.png figure=1 actual_width=2000 actual_height=2000 framebuffer_width=2000 framebuffer_height=2000 requested_gui_scale=4 effective_gui_scale=4 logical_width=500 logical_height=500\n\
             SFM_GAME_PUPPET_VIEWPORT_RETAINED keep_open_seconds=5 variant=2000x2000@4 actual_width=2000 actual_height=2000\n\
             SFM_GAME_PUPPET_VIEWPORT_RESTORED actual_width=1280 actual_height=720 framebuffer_width=1280 framebuffer_height=720 effective_gui_scale=3 logical_width=427 logical_height=240",
        );
        let capture = metadata.get("held.png").unwrap();
        let viewport = capture.viewport.as_ref().unwrap();
        assert_eq!(capture.variant.as_deref(), Some("2000x2000@4"));
        assert_eq!(viewport.actual_window_width, 2000);
        assert_eq!(viewport.actual_window_height, 2000);
        assert_eq!(viewport.framebuffer_width, 2000);
        assert_eq!(viewport.framebuffer_height, 2000);
        assert_eq!(viewport.requested_gui_scale, "4");
        assert_eq!(viewport.effective_gui_scale, 4);
        assert_eq!(viewport.logical_width, 500);
        assert_eq!(viewport.logical_height, 500);
    }
}
