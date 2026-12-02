use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct NamedQueryV1 {
    pub id: String,
    pub expression: String,
}
