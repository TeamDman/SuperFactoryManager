use crate::java_analysis::JavaFileFacts;
use std::sync::Arc;

pub(super) struct DefinitionFactSnapshot {
    pub(super) facts: Vec<Arc<JavaFileFacts>>,
    pub(super) fact_parse_micros: u64,
    pub(super) reparsed_files: u64,
}
