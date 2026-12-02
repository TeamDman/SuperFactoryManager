use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct CompletionWitnessesV1 {
    pub changed_domain: Vec<String>,
    pub approved_raw: Vec<String>,
    pub approved_effective: Vec<String>,
    pub remaining: Vec<String>,
    pub blocking: Vec<String>,
    pub suspended: Vec<String>,
    pub missing: Vec<String>,
    pub deferred: Vec<String>,
    pub unsupported: Vec<String>,
    pub stale_producer: Vec<String>,
}
