use super::reviewed_line_range::ReviewedLineRange;
use facet::Facet;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct ReviewedSubregion {
    pub allowed_features: BTreeSet<String>,
    /// Exactly one range per region witness ID, including empty ranges.
    pub witness_lines: BTreeMap<String, ReviewedLineRange>,
}
