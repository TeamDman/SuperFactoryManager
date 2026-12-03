use crate::jar_build::json_path::JsonOptionalPath;
use crate::jar_build::json_path::JsonPath;
use facet::Facet;
use sfm_lockfile::ArtifactSource;
use sfm_lockfile::SourceBuildProvenance;
use sfm_lockfile::SourceGitProvenance;
use std::path::PathBuf;

#[derive(Clone, Debug, Facet)]
pub(crate) struct ArtifactPortabilityIssue {
    pub(crate) coordinate: Option<String>,
    pub(crate) source: ArtifactSource,
    #[facet(proxy = JsonPath)]
    pub(crate) cache_path: PathBuf,
    #[facet(proxy = JsonOptionalPath)]
    pub(crate) original_path: Option<PathBuf>,
    #[facet(default)]
    #[facet(proxy = JsonOptionalPath)]
    pub(crate) source_relative_path: Option<PathBuf>,
    #[facet(default)]
    pub(crate) source_git: Option<SourceGitProvenance>,
    #[facet(default)]
    pub(crate) source_build: Option<SourceBuildProvenance>,
    pub(crate) reason: String,
    pub(crate) remediation: String,
}
