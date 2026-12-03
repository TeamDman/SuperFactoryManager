use super::region_review::RegionReview;
use facet::Facet;

/// Migration evidence only: a changed witness invalidates this entire review.
#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct RegionReviewReport {
    pub algorithm: String,
    pub input_fingerprint: String,
    pub regions: Vec<RegionReview>,
}
