use crate::java_analysis::JavaUsageResolutionSurface;
use std::sync::Arc;
use std::sync::Mutex;

pub(super) type UsageResolutionSlot = Arc<Mutex<Option<Arc<JavaUsageResolutionSurface>>>>;
