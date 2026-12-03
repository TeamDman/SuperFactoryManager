use super::BuildMode;
use super::ProjectBuildRequest;

/// Package a mod jar or resolve the corresponding build plan.
#[derive(Clone, Debug)]
pub struct BuildRequest {
    pub project: ProjectBuildRequest,
    pub mode: BuildMode,
    /// Create-only filename in one projection's existing build/libs directory.
    pub output_name: Option<String>,
}
