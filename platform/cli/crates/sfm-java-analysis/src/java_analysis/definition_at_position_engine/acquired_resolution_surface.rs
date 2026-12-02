use super::usage_resolution_slot::UsageResolutionSlot;
use crate::java_analysis::JavaDefinitionResolutionSurface;
use std::sync::Arc;

pub(super) struct AcquiredResolutionSurface {
    pub(super) surface: Arc<JavaDefinitionResolutionSurface>,
    pub(super) usage_slot: UsageResolutionSlot,
    pub(super) fact_parse_micros: u64,
    pub(super) link_micros: u64,
    pub(super) reparsed_files: u64,
}
