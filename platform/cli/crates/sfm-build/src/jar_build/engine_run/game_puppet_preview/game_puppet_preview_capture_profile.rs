use facet::Facet;

#[derive(Debug, Facet)]
pub struct GamePuppetPreviewCaptureProfile {
    #[facet(rename = "nativeMainRenderTarget")]
    pub(crate) native_main_render_target: bool,
    #[facet(default)]
    pub composition: String,
    #[facet(rename = "hideHud")]
    pub(crate) hide_hud: bool,
    #[facet(rename = "clearTransientOverlays")]
    pub(crate) clear_transient_overlays: bool,
}
