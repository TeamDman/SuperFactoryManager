use super::UnitSurfaceCoverage;
use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct ReleaseReviewQueryResultV1 {
    pub schema: String,
    pub expression: String,
    pub normalized_expression: String,
    pub review_unit_ids: Vec<String>,
    pub surface_coverage: Vec<UnitSurfaceCoverage>,
}
