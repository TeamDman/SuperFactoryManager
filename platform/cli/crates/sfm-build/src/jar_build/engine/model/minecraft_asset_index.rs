use facet::Facet;
use sfm_core::hash::ContentHash;

#[derive(Debug, Facet)]
pub(crate) struct MinecraftAssetIndex {
    pub(crate) id: String,
    pub(crate) url: String,
    pub(crate) sha1: ContentHash,
    pub(crate) size: u64,
}
