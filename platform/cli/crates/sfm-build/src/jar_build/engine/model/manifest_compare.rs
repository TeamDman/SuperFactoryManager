use facet::Facet;
use sfm_core::hash::ContentHash;

#[derive(Debug, Facet)]
pub(crate) struct ManifestCompare {
    pub(crate) compared: bool,
    pub(crate) changed: bool,
    pub(crate) ignored_implementation_timestamp: bool,
    #[facet(rename = "gradle_sha1")]
    pub(crate) gradle_hash: Option<ContentHash>,
    #[facet(rename = "rust_sha1")]
    pub(crate) rust_hash: Option<ContentHash>,
}
