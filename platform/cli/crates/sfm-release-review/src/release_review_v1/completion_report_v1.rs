use super::CompletionStatusV1;
use super::CompletionWitnessesV1;
use super::UnitSurfaceCoverage;
use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct CompletionReportV1 {
    pub schema: String,
    pub status: CompletionStatusV1,
    pub review_semantic_state_hash: String,
    pub changed_domain: usize,
    pub approved_raw: usize,
    pub approved_effective: usize,
    pub remaining: usize,
    pub blocking: usize,
    pub suspended: usize,
    pub missing: usize,
    pub deferred: usize,
    pub unsupported: usize,
    pub stale_producer: usize,
    pub witnesses: CompletionWitnessesV1,
    pub diagnostics: Vec<String>,
    pub surface_coverage: Vec<UnitSurfaceCoverage>,
}
