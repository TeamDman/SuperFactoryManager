use facet::Facet;
use sfm_core::hash::ContentHash;

#[derive(Debug, Facet)]
pub(crate) struct ChangedEntry {
    pub(crate) path: String,
    #[facet(alias = "gradle_sha1")]
    pub(crate) gradle_hash: ContentHash,
    #[facet(alias = "rust_sha1")]
    pub(crate) rust_hash: ContentHash,
}
