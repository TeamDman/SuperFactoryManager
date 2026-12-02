use facet::Facet;

#[derive(Facet, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct JavaInteractionRegionAxisOutput {
    pub start_inclusive: u64,
    pub end_exclusive: u64,
}
