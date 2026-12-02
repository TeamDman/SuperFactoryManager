use super::manifest::Manifest;
use super::row::Row;
use crate::cli::source::catalog_release_distance::DistanceReport;
use facet::Facet;

#[derive(Clone, Debug, Facet)]
pub(super) struct Summary {
    pub(super) schema: String,
    pub(super) manifest: Manifest,
    pub(super) rows: Vec<Row>,
    pub(super) elapsed_ms: u64,
    pub(super) max_seconds: Option<u64>,
    pub(super) time_limit_exceeded: bool,
    pub(super) jar_distance: Option<DistanceReport>,
    pub(super) passed: usize,
    pub(super) reused: usize,
    pub(super) failed: usize,
    pub(super) blocked: usize,
    pub(super) skipped: usize,
    #[facet(rename = "summary_path")]
    pub(super) path: String,
}
