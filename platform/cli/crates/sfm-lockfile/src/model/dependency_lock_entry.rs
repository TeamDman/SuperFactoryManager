use super::DependencySource;
use crate::json_path::JsonPath;
use facet::Facet;
use std::path::PathBuf;

#[derive(Clone, Debug, Facet)]
pub struct DependencyLockEntry {
    pub configuration: String,
    pub notation: String,
    pub resolved_notation: String,
    pub source: DependencySource,
    pub dynamic_version: bool,
    #[facet(proxy = JsonPath)]
    pub cache_path: PathBuf,
}
