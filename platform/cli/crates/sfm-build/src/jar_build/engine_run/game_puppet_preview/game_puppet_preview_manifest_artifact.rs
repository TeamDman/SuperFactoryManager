use crate::jar_build::hash::ContentHash;
use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct GamePuppetPreviewManifestArtifact {
    pub(crate) puppet: String,
    pub(crate) artifact: String,
    pub(crate) variant: String,
    pub(crate) format: String,
    #[facet(rename = "contentType")]
    pub(crate) content_type: String,
    pub(crate) path: String,
    pub(crate) bytes: u64,
    pub(crate) hash: ContentHash,
}
