use facet::Facet;

#[derive(Clone, Debug, Eq, Facet, Ord, PartialEq, PartialOrd)]
#[facet(deny_unknown_fields)]
pub struct InvalidationKeyV1 {
    pub owner: String,
    pub generation: String,
    pub fingerprint: String,
}
