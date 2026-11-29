use crate::json_path::JsonPath;
use facet::Facet;
use std::path::PathBuf;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct WeakArtifactValidation {
    #[facet(proxy = JsonPath)]
    pub metadata_path: PathBuf,
    pub mod_id: String,
    pub version: String,
}
