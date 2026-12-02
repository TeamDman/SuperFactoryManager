use crate::jar_build::hash::ContentHash;
use std::path::PathBuf;

#[derive(Debug)]
pub(super) struct GamePuppetPreviewDataArtifact {
    pub(super) puppet_name: String,
    pub(super) variant: String,
    pub(super) artifact_name: String,
    pub(super) format: String,
    pub(super) content_type: String,
    pub(super) relative_path: PathBuf,
    pub(super) bytes: u64,
    pub(super) hash: ContentHash,
}
