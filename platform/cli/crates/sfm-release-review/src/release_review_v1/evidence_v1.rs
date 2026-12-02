use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct EvidenceV1 {
    pub key: String,
    pub value: String,
}
