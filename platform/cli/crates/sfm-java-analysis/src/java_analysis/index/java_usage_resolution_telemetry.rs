#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct JavaUsageResolutionTelemetry {
    pub(crate) target_cache_hits: u64,
    pub(crate) target_build_micros: u64,
    pub(crate) candidate_files: u64,
    pub(crate) parsed_files: u64,
    pub(crate) retained_rows: u64,
    pub(crate) discarded_candidates: u64,
    pub(crate) cache_entries: u64,
    pub(crate) cache_retained_bytes: u64,
    pub(crate) cache_evictions: u64,
}
