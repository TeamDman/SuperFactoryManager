use facet::Facet;
use sfm_projection::sync::SyncReport;

#[derive(Debug, Facet)]
pub(super) struct SyncStageLog {
    schema: String,
    projection_key: String,
    created: Vec<String>,
    updated: Vec<String>,
    removed: Vec<String>,
    unchanged_count: usize,
    writes_performed: bool,
}

impl SyncStageLog {
    #[must_use]
    pub(super) fn from_report(key: &str, report: SyncReport, writes_performed: bool) -> Self {
        Self {
            schema: "sfm:core_project_sync_summary@1".to_owned(),
            projection_key: key.to_owned(),
            created: report.created,
            updated: report.updated,
            removed: report.removed,
            unchanged_count: report.unchanged.len(),
            writes_performed,
        }
    }
}
