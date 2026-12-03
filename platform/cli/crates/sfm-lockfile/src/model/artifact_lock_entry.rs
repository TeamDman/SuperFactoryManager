use super::ArtifactSource;
use super::SourceBuildProvenance;
use super::SourceGitProvenance;
use super::WeakArtifactValidation;
use crate::json_path::JsonOptionalPath;
use crate::json_path::JsonPath;
use facet::Facet;
use sfm_core::hash::ContentHash;
use std::path::PathBuf;

#[derive(Clone, Debug, Facet)]
pub struct ArtifactLockEntry {
    pub coordinate: Option<String>,
    pub source: ArtifactSource,
    pub repository: Option<String>,
    pub url: Option<String>,
    #[facet(proxy = JsonPath)]
    pub cache_path: PathBuf,
    #[facet(proxy = JsonOptionalPath)]
    pub original_path: Option<PathBuf>,
    #[facet(default)]
    #[facet(proxy = JsonOptionalPath)]
    pub source_relative_path: Option<PathBuf>,
    #[facet(default)]
    pub source_git: Option<SourceGitProvenance>,
    #[facet(default)]
    pub source_build: Option<SourceBuildProvenance>,
    #[facet(alias = "sha1")]
    pub hash: ContentHash,
    #[facet(default)]
    pub weak: Option<WeakArtifactValidation>,
}
impl ArtifactLockEntry {
    /// Whether both entries name the same coordinate or coordinate-less cache path.
    #[must_use]
    pub fn same_locked_artifact(&self, other: &Self) -> bool {
        if self.coordinate.is_some() || other.coordinate.is_some() {
            return self.coordinate == other.coordinate;
        }
        self.cache_path == other.cache_path
    }
}
