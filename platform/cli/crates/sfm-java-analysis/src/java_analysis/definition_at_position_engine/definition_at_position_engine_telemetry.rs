use super::DefinitionAtPositionEngineCacheSnapshot;
use facet::Facet;

/// Per-request stage timing and cache deltas. Paths and source text are deliberately absent.
#[derive(Facet, Clone, Debug, Eq, PartialEq)]
pub struct DefinitionAtPositionEngineTelemetry {
    pub source_snapshot_micros: u64,
    pub fact_parse_micros: u64,
    pub link_micros: u64,
    pub lookup_micros: u64,
    pub total_micros: u64,
    pub fact_cache_hits: u64,
    pub fact_cache_misses: u64,
    pub resolution_cache_hits: u64,
    pub resolution_cache_misses: u64,
    pub resolution_cache_entries: u64,
    pub resolution_declarations: u64,
    pub resolution_types: u64,
    pub resolution_fields: u64,
    pub resolution_methods: u64,
    pub usage_index_build_micros: u64,
    pub usage_index_cache_hits: u64,
    pub usage_index_candidate_files: u64,
    pub usage_index_parsed_files: u64,
    pub usage_index_retained_rows: u64,
    pub usage_index_cache_entries: u64,
    pub usage_index_cache_retained_bytes: u64,
    pub usage_index_cache_evictions: u64,
    pub reparsed_files: u64,
    pub source_files: u64,
    pub cache: DefinitionAtPositionEngineCacheSnapshot,
}
