use super::node_output_state::NodeOutputState;
use crate::jar_build::json_path::JsonPath;
use facet::Facet;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub(crate) struct NodeState {
    pub(crate) schema_version: u32,
    pub(crate) id: String,
    pub(crate) status: String,
    pub(crate) started_at_unix_ms: u128,
    pub(crate) duration_ms: u128,
    #[facet(proxy = JsonPath)]
    pub(crate) java_executable: PathBuf,
    pub(crate) java_version: String,
    pub(crate) inputs: Vec<String>,
    pub(crate) outputs: Vec<NodeOutputState>,
}
