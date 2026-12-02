use super::game_puppet_preview_capture_metadata::GamePuppetPreviewCaptureMetadata;
use super::game_puppet_preview_viewport_crop::GamePuppetPreviewViewportCrop;
use crate::jar_build::hash::ContentHash;
use std::path::PathBuf;

#[derive(Debug)]
pub(super) struct GamePuppetPreviewArtifact {
    pub(super) puppet_name: String,
    pub(super) variant: String,
    pub(super) capture_name: String,
    pub(super) figure_number: u32,
    pub(super) relative_path: PathBuf,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) caption_pixel_height: u32,
    pub(super) viewport_crop: GamePuppetPreviewViewportCrop,
    pub(super) hash: ContentHash,
    pub(super) metadata: GamePuppetPreviewCaptureMetadata,
}
