use super::ProjectTargets;
use super::SourceCatalogQuery;

/// Query the static source catalog for selected projects.
#[derive(Clone, Debug)]
pub struct SourceCatalogRequest {
    pub targets: ProjectTargets,
    pub query: SourceCatalogQuery,
}
