use super::usage_resolution_slot::UsageResolutionSlot;
use crate::java_analysis::JavaDefinitionResolutionSurface;
use std::sync::Arc;

pub(super) struct CachedResolutionSurface {
    pub(super) surface: Arc<JavaDefinitionResolutionSurface>,
    pub(super) usages: UsageResolutionSlot,
    pub(super) last_access: u64,
}
