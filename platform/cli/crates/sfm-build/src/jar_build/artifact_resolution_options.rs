use std::path::PathBuf;

/// Artifact origins that may be used when resolving a native build.
#[derive(Clone, Debug, Default)]
pub struct ArtifactResolutionOptions {
    pub allow_local_artifact_cache: bool,
    pub artifact_sources: Vec<PathBuf>,
    pub require_portable_artifacts: bool,
}
