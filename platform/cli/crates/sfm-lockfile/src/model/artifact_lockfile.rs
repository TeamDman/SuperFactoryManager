use super::ArtifactLockEntry;
use super::DependencyLockEntry;
use super::Repository;
use crate::json_path::JsonPath;
use crate::toolchain_lockfile_schema::neoform::NeoformToolchain;
use facet::Facet;
use std::path::PathBuf;

#[derive(Clone, Debug, Facet)]
pub struct ArtifactLockfile {
    pub schema_version: u32,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub neoform: Option<NeoformToolchain>,
    pub minecraft_version: String,
    #[facet(proxy = JsonPath)]
    pub maven_cache_dir: PathBuf,
    pub allow_local_artifact_cache: bool,
    pub repositories: Vec<Repository>,
    pub dependencies: Vec<DependencyLockEntry>,
    pub artifacts: Vec<ArtifactLockEntry>,
}
