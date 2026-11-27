use facet::Facet;

#[derive(Clone, Debug, Facet)]
#[facet(deny_unknown_fields)]
pub struct CoreFeatureDefinition {
    pub supported_targets: Vec<String>,
    pub requires: Vec<String>,
}
