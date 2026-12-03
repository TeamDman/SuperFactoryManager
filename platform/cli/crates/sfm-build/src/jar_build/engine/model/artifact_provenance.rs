use crate::jar_build::json_path::JsonOptionalPath;
use facet::Facet;
use sfm_core::hash::ContentHash;
use sfm_lockfile::ArtifactSource;
use sfm_lockfile::SourceBuildProvenance;
use sfm_lockfile::SourceGitProvenance;
use std::path::PathBuf;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub(crate) struct ArtifactProvenance {
    pub(crate) schema_version: u32,
    pub(crate) source: ArtifactSource,
    pub(crate) coordinate: Option<String>,
    pub(crate) repository: Option<String>,
    pub(crate) url: Option<String>,
    #[facet(proxy = JsonOptionalPath)]
    pub(crate) original_path: Option<PathBuf>,
    #[facet(default)]
    #[facet(proxy = JsonOptionalPath)]
    pub(crate) source_relative_path: Option<PathBuf>,
    #[facet(default)]
    pub(crate) source_git: Option<SourceGitProvenance>,
    #[facet(default)]
    pub(crate) source_build: Option<SourceBuildProvenance>,
    #[facet(alias = "sha1")]
    pub(crate) hash: ContentHash,
}
