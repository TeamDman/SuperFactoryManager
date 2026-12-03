use super::ProjectBuildOptions;
use super::ProjectTargets;

/// Selection and native compiler inputs for build, run, test, and source acquisition.
#[derive(Clone, Debug)]
pub struct ProjectBuildRequest {
    pub targets: ProjectTargets,
    pub build: ProjectBuildOptions,
}
