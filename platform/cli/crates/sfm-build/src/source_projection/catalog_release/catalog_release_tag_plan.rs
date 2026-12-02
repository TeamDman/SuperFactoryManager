use facet::Facet;

/// Observed HEAD/ref state and a proposed tag name. This carries no eligibility
/// or commit-binding authority, and no Git references are created.
#[derive(Debug, Facet)]
pub struct CatalogReleaseTagPlan {
    pub name: String,
    pub commit: String,
    pub working_tree_clean: bool,
    pub existing_object_id: Option<String>,
    pub created: bool,
}
