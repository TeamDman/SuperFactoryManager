use facet::Facet;
use sfm_core::hash::ContentHash;

#[derive(Debug, Facet)]
pub(crate) struct GamePuppetPreviewManifestTerminalArtifact {
    pub(crate) puppet: String,
    pub(crate) artifact: String,
    pub(crate) variant: String,
    pub(crate) kind: String,
    pub(crate) path: String,
    pub(crate) bytes: u64,
    pub(crate) hash: ContentHash,
}
