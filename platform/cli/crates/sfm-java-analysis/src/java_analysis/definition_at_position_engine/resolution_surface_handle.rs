use super::usage_resolution_slot::UsageResolutionSlot;
use crate::java_analysis::JavaDefinitionResolutionSurface;
use std::sync::Arc;

pub(super) type ResolutionSurfaceHandle =
    (Arc<JavaDefinitionResolutionSurface>, UsageResolutionSlot);
