use super::ArtifactResolutionOptions;
use super::BuildCacheOptions;
use super::BuildExecutionOptions;
use std::path::PathBuf;

/// Toolchain, artifact, and execution choices shared by operations that compile a project.
#[derive(Clone, Debug, Default)]
pub struct ProjectBuildOptions {
    pub cache: BuildCacheOptions,
    pub artifacts: ArtifactResolutionOptions,
    pub execution: BuildExecutionOptions,
    pub java_home: Option<PathBuf>,
}
