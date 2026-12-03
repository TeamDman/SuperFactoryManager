use std::collections::BTreeSet;

/// Reviewed functional owners allowed to account for differing source regions.
///
/// This is not an inferred release/development switch. Correlated candidates
/// remain ambiguous and are rejected rather than arbitrarily choosing a flag.
#[derive(Clone, Debug, Default)]
pub struct ConsolidationOptions {
    pub allowed_features: BTreeSet<String>,
}
