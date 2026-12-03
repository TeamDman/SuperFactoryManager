use std::path::PathBuf;

/// Filesystem authority corresponding one-to-one with a public source-root
/// projection. This stays out of ordinary reports so absolute paths are only
/// disclosed by explicitly local worker handshakes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JavaSourceRootAuthority {
    pub root_id: String,
    pub source_set: String,
    pub canonical_absolute_path: PathBuf,
    pub report_root_path: String,
}
