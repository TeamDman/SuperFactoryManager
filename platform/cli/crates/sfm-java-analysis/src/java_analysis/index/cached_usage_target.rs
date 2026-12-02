use super::usage_at_position_scan::UsageAtPositionScan;
use std::sync::Arc;

pub(super) struct CachedUsageTarget {
    pub(super) scan: Arc<UsageAtPositionScan>,
    pub(super) retained_bytes: usize,
    pub(super) last_access: u64,
}
