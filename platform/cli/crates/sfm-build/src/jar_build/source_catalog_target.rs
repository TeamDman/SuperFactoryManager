use super::InvocationContext;
use super::ProjectTargets;
use std::path::PathBuf;

#[derive(Debug)]
pub(super) enum SourceCatalogTarget {
    Selected {
        targets: Box<ProjectTargets>,
        invocation: InvocationContext,
    },
    GeneratedProject(PathBuf),
}
