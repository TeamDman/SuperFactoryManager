use super::changed_entry::ChangedEntry;
use super::manifest_compare::ManifestCompare;
use crate::jar_build::json_path::JsonPath;
use facet::Facet;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub(crate) struct JarCompareReport {
    #[facet(proxy = JsonPath)]
    pub(crate) gradle_jar: PathBuf,
    #[facet(proxy = JsonPath)]
    pub(crate) rust_jar: PathBuf,
    pub(crate) strict_manifest: bool,
    pub(crate) matches: bool,
    pub(crate) total_gradle_entries: usize,
    pub(crate) total_rust_entries: usize,
    pub(crate) compared_entries: usize,
    pub(crate) missing_entries: Vec<String>,
    pub(crate) extra_entries: Vec<String>,
    pub(crate) changed_entries: Vec<ChangedEntry>,
    pub(crate) manifest: ManifestCompare,
}
