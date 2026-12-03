use std::path::PathBuf;

#[derive(Debug)]
pub(in crate::jar_build::engine) struct ComparePaths {
    pub(in crate::jar_build::engine) gradle_jar: PathBuf,
    pub(in crate::jar_build::engine) rust_jar: PathBuf,
}
