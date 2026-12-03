use super::artifact_provenance::ArtifactProvenance;
use crate::jar_build::ArtifactId;
use crate::jar_build::ArtifactPurpose;
use crate::jar_build::json_path::JsonPath;
use facet::Facet;
use sfm_core::hash::ContentHash;
use std::path::PathBuf;

#[derive(Clone, Debug, Facet)]
pub(crate) struct ArtifactPlan {
    pub(crate) id: ArtifactId,
    pub(crate) coordinate: Option<String>,
    pub(crate) repository: Option<String>,
    pub(crate) url: Option<String>,
    #[facet(proxy = JsonPath)]
    pub(crate) cache_path: PathBuf,
    #[facet(rename = "sha1")]
    pub(crate) content_hash: Option<ContentHash>,
    pub(crate) downloaded: bool,
    pub(crate) required_for: ArtifactPurpose,
    pub(crate) provenance: ArtifactProvenance,
}
