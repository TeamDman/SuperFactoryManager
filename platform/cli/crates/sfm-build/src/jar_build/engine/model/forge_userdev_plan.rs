use super::artifact_plan::ArtifactPlan;
use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct ForgeUserdevPlan {
    pub(crate) artifact: ArtifactPlan,
    pub(crate) spec: Option<i64>,
    pub(crate) mcp: Option<String>,
    pub(crate) neo_form: Option<String>,
    pub(crate) sources: Option<String>,
    pub(crate) universal: Option<String>,
    pub(crate) binpatcher: Option<String>,
    pub(crate) patches: Option<String>,
    pub(crate) patches_original_prefix: Option<String>,
    pub(crate) patches_modified_prefix: Option<String>,
    pub(crate) access_transformers: Vec<String>,
    pub(crate) side_strippers: Vec<String>,
    pub(crate) modules: Vec<String>,
    pub(crate) libraries: Vec<String>,
    pub(crate) module_count: usize,
    pub(crate) library_count: usize,
    pub(crate) test_libraries: Vec<String>,
    pub(crate) run_configs: Vec<String>,
}
