use crate::java_analysis::JavaFileFacts;

#[derive(Clone)]
pub(super) struct CachedFact {
    pub(super) facts: JavaFileFacts,
    pub(super) retained_bytes: usize,
    pub(super) last_access: u64,
}
