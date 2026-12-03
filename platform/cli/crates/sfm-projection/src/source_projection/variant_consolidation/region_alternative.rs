use super::region_payload::RegionPayload;
use super::region_witness::RegionWitness;
use facet::Facet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct RegionAlternative {
    pub payload: RegionPayload,
    pub payload_sha256: String,
    pub line_count: usize,
    pub witnesses: Vec<RegionWitness>,
}
