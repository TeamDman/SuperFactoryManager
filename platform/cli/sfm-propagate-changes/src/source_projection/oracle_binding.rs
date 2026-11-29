use facet::Facet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub(crate) struct OracleBinding {
    pub projection: String,
    pub target_id: String,
    pub environment: String,
    pub reference: String,
    pub commit: String,
    pub tree: String,
    pub source_prefix: String,
    pub expected_files: usize,
    pub inventory_identity: String,
}
