use super::reviewed_subregion::ReviewedSubregion;
use facet::Facet;
use std::collections::BTreeSet;

/// Explicit, reviewed ownership for one fingerprint-bound conditional region.
#[derive(Clone, Debug, Default, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct ReviewedRegionOwnership {
    pub allowed_features: BTreeSet<String>,
    /// Used only for content: partition every witnessed payload contiguously.
    /// The parent owner set must be empty when subregions supply their own sets.
    pub subregions: Vec<ReviewedSubregion>,
}
