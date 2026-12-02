use super::game_puppet_preview_variant_observation::GamePuppetPreviewVariantObservation;
use super::game_puppet_preview_viewport_crop::GamePuppetPreviewViewportCrop;
use crate::jar_build::engine::GamePuppetPreviewCamera;
use crate::jar_build::hash::ContentHash;
use facet::Facet;

#[derive(Debug, Facet)]
pub struct GamePuppetPreviewManifestCapture {
    pub puppet: String,
    pub figure: u32,
    pub capture: String,
    #[facet(default)]
    pub variant: String,
    #[facet(default)]
    pub viewport: Option<GamePuppetPreviewVariantObservation>,
    pub path: String,
    pub width: u32,
    pub height: u32,
    #[facet(rename = "captionPixelHeight")]
    #[facet(default)]
    pub caption_pixel_height: u32,
    #[facet(rename = "viewportCrop")]
    #[facet(default)]
    pub viewport_crop: Option<GamePuppetPreviewViewportCrop>,
    pub hash: ContentHash,
    pub(crate) camera: Option<GamePuppetPreviewCamera>,
    pub(crate) screen: Option<String>,
    #[facet(rename = "hudHidden")]
    pub(crate) hud_hidden: Option<bool>,
}
