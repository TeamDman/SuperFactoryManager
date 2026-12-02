use crate::jar_build::hash::ContentHash;
use crate::jar_build::json_path::JsonPath;
use facet::Facet;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub(crate) struct NodeOutputState {
    #[facet(proxy = JsonPath)]
    pub(crate) path: PathBuf,
    pub(crate) exists: bool,
    pub(crate) sha1: Option<ContentHash>,
}
