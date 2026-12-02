use super::fact_cache_key::FactCacheKey;
use crate::java_analysis::JavaSourceFile;

pub(super) struct DefinitionSourceSnapshot {
    pub(super) files: Vec<JavaSourceFile>,
    pub(super) sources: Vec<String>,
    pub(super) keys: Vec<FactCacheKey>,
    pub(super) source_snapshot_micros: u64,
}
