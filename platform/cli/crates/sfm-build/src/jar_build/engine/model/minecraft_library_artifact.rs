use facet::Facet;
use sfm_core::hash::ContentHash;

#[derive(Debug, Facet)]
pub(crate) struct MinecraftLibraryArtifact {
    pub(crate) url: String,
    pub(crate) path: String,
    #[facet(default)]
    pub(crate) sha1: Option<ContentHash>,
}
