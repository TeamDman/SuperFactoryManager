use super::forge_binpatcher_config::ForgeBinpatcherConfig;
use super::string_list::StringList;
use crate::jar_build::engine::engine_run::ForgeRunConfig;
use facet::Facet;
use std::collections::BTreeMap;

#[derive(Debug, Default, Facet)]
pub(crate) struct ForgeUserdevConfig {
    #[facet(default)]
    pub(crate) spec: Option<i64>,
    #[facet(default)]
    pub(crate) mcp: Option<String>,
    #[facet(rename = "neoForm", default)]
    pub(crate) neo_form: Option<String>,
    #[facet(default)]
    pub(crate) sources: Option<String>,
    #[facet(default)]
    pub(crate) universal: Option<String>,
    #[facet(default)]
    pub(crate) binpatcher: Option<ForgeBinpatcherConfig>,
    #[facet(default)]
    pub(crate) patches: Option<String>,
    #[facet(rename = "patchesOriginalPrefix", default)]
    pub(crate) patches_original_prefix: Option<String>,
    #[facet(rename = "patchesModifiedPrefix", default)]
    pub(crate) patches_modified_prefix: Option<String>,
    #[facet(default)]
    pub(crate) ats: Option<StringList>,
    #[facet(default)]
    pub(crate) sass: Option<StringList>,
    #[facet(default)]
    pub(crate) modules: Vec<String>,
    #[facet(default)]
    pub(crate) libraries: Vec<String>,
    #[facet(rename = "testLibraries", default)]
    pub(crate) test_libraries: Vec<String>,
    #[facet(default)]
    pub(crate) runs: BTreeMap<String, ForgeRunConfig>,
}
