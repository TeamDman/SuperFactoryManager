use facet::Facet;
use sfm_core::hash::ContentHash;

#[derive(Debug, Facet)]
pub(crate) struct MinecraftAssetObject {
    pub(crate) hash: ContentHash,
}
