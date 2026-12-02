use facet::Facet;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Facet)]
pub(crate) struct GamePuppetPreviewCamera {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) z: f64,
    pub(crate) yaw: f64,
    pub(crate) pitch: f64,
}

pub(super) fn parse_game_puppet_preview_camera(
    fields: &BTreeMap<&str, &str>,
) -> Option<GamePuppetPreviewCamera> {
    let parse = |name| {
        fields
            .get(name)?
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
    };
    Some(GamePuppetPreviewCamera {
        x: parse("camera_x")?,
        y: parse("camera_y")?,
        z: parse("camera_z")?,
        yaw: parse("camera_yaw")?,
        pitch: parse("camera_pitch")?,
    })
}
