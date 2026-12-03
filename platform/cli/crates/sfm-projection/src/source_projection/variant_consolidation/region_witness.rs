use facet::Facet;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct RegionWitness {
    pub id: String,
    pub minecraft_version: String,
    pub features: BTreeMap<String, bool>,
}
