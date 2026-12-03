use super::artifact_plan::ArtifactPlan;
use facet::Facet;
use std::collections::BTreeMap;

#[derive(Debug, Facet)]
pub(crate) struct McpConfigPlan {
    pub(crate) artifact: ArtifactPlan,
    pub(crate) joined_steps: Vec<String>,
    pub(crate) function_coordinates: BTreeMap<String, String>,
    pub(crate) function_count: usize,
    pub(crate) data_keys: Vec<String>,
    pub(crate) library_count: usize,
}
