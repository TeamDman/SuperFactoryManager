use sfm_lockfile::ArtifactSource;
use sfm_lockfile::SourceBuildProvenance;
use sfm_lockfile::SourceGitProvenance;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub(in crate::jar_build::engine) struct ArtifactPortabilityInput {
    pub(in crate::jar_build::engine) coordinate: Option<String>,
    pub(in crate::jar_build::engine) source: ArtifactSource,
    pub(in crate::jar_build::engine) cache_path: PathBuf,
    pub(in crate::jar_build::engine) original_path: Option<PathBuf>,
    pub(in crate::jar_build::engine) source_relative_path: Option<PathBuf>,
    pub(in crate::jar_build::engine) source_git: Option<SourceGitProvenance>,
    pub(in crate::jar_build::engine) source_build: Option<SourceBuildProvenance>,
}
