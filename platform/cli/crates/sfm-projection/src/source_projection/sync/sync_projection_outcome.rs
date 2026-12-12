use super::SyncReport;

/// Result of synchronizing one projection inside a parallel catalog sync batch.
#[derive(Clone, Debug)]
pub enum SyncProjectionOutcome {
    Synced {
        report: SyncReport,
        writes_performed: bool,
    },
    Failed(String),
    Skipped(String),
}
