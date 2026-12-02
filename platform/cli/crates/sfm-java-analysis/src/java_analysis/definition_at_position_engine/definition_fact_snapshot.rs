use crate::java_analysis::JavaFileFacts;

pub(super) struct DefinitionFactSnapshot {
    pub(super) facts: Vec<JavaFileFacts>,
    pub(super) fact_parse_micros: u64,
    pub(super) reparsed_files: u64,
}
