use std::path::PathBuf;

/// One acquired dependency-source root that may turn an indexed portable span
/// into an exact, hash-witnessed source location. These roots are resolved once
/// by the CLI's lockfile/source-provider machinery and are not analysis inputs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DefinitionDependencySourceRoot {
    pub root_id: String,
    pub report_prefix: String,
    pub source_set: String,
    pub canonical_absolute_path: PathBuf,
}
