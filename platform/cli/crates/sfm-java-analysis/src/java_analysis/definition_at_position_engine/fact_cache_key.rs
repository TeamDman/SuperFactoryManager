#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct FactCacheKey {
    pub(super) workspace_generation: u64,
    pub(super) sequence: u64,
    pub(super) root_id: String,
    pub(super) root_relative_path: String,
    pub(super) report_path: String,
    pub(super) source_set: String,
    pub(super) content_hash: String,
}
