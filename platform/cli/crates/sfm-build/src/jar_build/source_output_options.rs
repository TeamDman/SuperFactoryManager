use super::ProjectBuildRequest;
use super::SourceOutputLayout;

#[derive(Clone, Debug)]
pub struct SourceOutputOptions {
    pub project: ProjectBuildRequest,
    pub layout: SourceOutputLayout,
}
