#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct ResolutionSurfaceCacheKey {
    pub(super) workspace_generation: u64,
    pub(super) fact_fingerprint: String,
}
