use crate::json_path::JsonPath;
use facet::Facet;
use std::path::PathBuf;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct SourceGitProvenance {
    #[facet(proxy = JsonPath)]
    pub root: PathBuf,
    pub commit: String,
    pub branch: String,
    pub dirty: bool,
    #[facet(default)]
    pub remote_url: Option<String>,
}
