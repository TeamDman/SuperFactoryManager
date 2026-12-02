use crate::review_session_v1::DocumentRangeV1;
use facet::Facet;

/// Pinned interval evidence, distinct from a query's work-unit membership.
#[derive(Clone, Debug, Facet, PartialEq)]
pub struct UnitSurfaceCoverage {
    pub review_unit_id: String,
    pub bounded: bool,
    pub required: Vec<DocumentRangeV1>,
    pub approved: Vec<DocumentRangeV1>,
    pub remaining: Vec<DocumentRangeV1>,
}

impl UnitSurfaceCoverage {
    pub(super) fn fully_approved(&self) -> bool {
        self.bounded && !self.required.is_empty() && self.remaining.is_empty()
    }
}
