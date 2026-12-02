use facet::Facet;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Facet)]
pub struct GamePuppetPreviewVariantObservation {
    #[facet(rename = "actualWindowWidth")]
    pub(crate) actual_window_width: u16,
    #[facet(rename = "actualWindowHeight")]
    pub(crate) actual_window_height: u16,
    #[facet(rename = "framebufferWidth")]
    pub framebuffer_width: u16,
    #[facet(rename = "framebufferHeight")]
    pub framebuffer_height: u16,
    #[facet(rename = "requestedGuiScale")]
    pub(crate) requested_gui_scale: String,
    #[facet(rename = "effectiveGuiScale")]
    pub(crate) effective_gui_scale: u16,
    #[facet(rename = "logicalWidth")]
    pub(crate) logical_width: u16,
    #[facet(rename = "logicalHeight")]
    pub(crate) logical_height: u16,
}

pub(in crate::jar_build::engine::engine_run) fn parse_game_puppet_preview_viewport(
    fields: &BTreeMap<&str, &str>,
) -> Option<GamePuppetPreviewVariantObservation> {
    let number = |name| fields.get(name)?.parse::<u16>().ok();
    Some(GamePuppetPreviewVariantObservation {
        actual_window_width: number("actual_width")?,
        actual_window_height: number("actual_height")?,
        framebuffer_width: number("framebuffer_width")?,
        framebuffer_height: number("framebuffer_height")?,
        requested_gui_scale: fields.get("requested_gui_scale")?.to_string(),
        effective_gui_scale: number("effective_gui_scale")?,
        logical_width: number("logical_width")?,
        logical_height: number("logical_height")?,
    })
}
