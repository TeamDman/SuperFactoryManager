use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JavaSourceFile {
    pub absolute_path: PathBuf,
    pub root_id: String,
    pub root_relative_path: String,
    pub report_path: String,
    pub source_set: String,
    /// Request-scoped current text. Ordinary workspaces read `absolute_path`;
    /// editor-location requests may replace exactly one document without
    /// mutating the source tree.
    pub source_override: Option<String>,
}
