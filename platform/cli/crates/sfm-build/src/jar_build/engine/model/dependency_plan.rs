use crate::jar_build::json_path::JsonPath;
use crate::toolchain_lockfile_schema;
use facet::Facet;
use sfm_lockfile::DependencySource;
use std::path::PathBuf;

#[derive(Clone, Debug, Facet)]
pub(crate) struct DependencyPlan {
    pub(crate) configuration: String,
    pub(crate) bundle: Option<toolchain_lockfile_schema::version::v3::BundlePolicyV3>,
    pub(crate) artifact_treatment: toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3,
    pub(crate) data_run_policy: toolchain_lockfile_schema::version::v3::DataRunPolicyV3,
    pub(crate) notation: String,
    pub(crate) resolved_notation: String,
    pub(crate) source: DependencySource,
    #[facet(proxy = JsonPath)]
    pub(crate) cache_path: PathBuf,
    pub(crate) url: Option<String>,
    pub(crate) dynamic_version: bool,
}
