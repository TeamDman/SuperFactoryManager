use super::SourceBuildSystem;
use crate::json_path::JsonPath;
use facet::Facet;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct SourceBuildProvenance {
    pub build_system: SourceBuildSystem,
    pub tasks: Vec<String>,
    pub environment: BTreeMap<String, String>,
    #[facet(proxy = JsonPath)]
    pub output_path: PathBuf,
}
