use crate::java_analysis::JavaFileFacts;
use std::sync::Arc;

#[derive(Clone)]
pub(super) struct CachedFact {
    pub(super) facts: Arc<JavaFileFacts>,
    pub(super) retained_bytes: usize,
    pub(super) last_access: u64,
}
