use super::ReviewSessionRepositoryRelationshipOutput;
use facet::Facet;

#[derive(Debug, Facet)]
pub struct ReviewSessionFreshnessOutput {
    pub schema: String,
    pub repository_relationships: Vec<ReviewSessionRepositoryRelationshipOutput>,
}
