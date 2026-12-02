use facet::Facet;

#[derive(Clone, Debug, Facet)]
pub(super) struct Manifest {
    pub(super) schema: String,
    pub(super) projections: Vec<String>,
    pub(super) stages: Vec<String>,
    pub(super) source_check_projections: Vec<String>,
    pub(super) read_workers: usize,
    pub(super) mutable_workers: usize,
    pub(super) junit_filter: Option<String>,
    pub(super) output_name: Option<String>,
    pub(super) published_inventory: Option<String>,
    pub(super) headless_filter: String,
    pub(super) state_root: String,
    pub(super) fresh: bool,
}
