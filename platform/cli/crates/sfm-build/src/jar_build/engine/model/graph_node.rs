use super::node_status::NodeStatus;
use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct GraphNode {
    pub(crate) id: String,
    pub(crate) kind: String,
    pub(crate) status: NodeStatus,
    pub(crate) inputs: Vec<String>,
    pub(crate) outputs: Vec<String>,
    pub(crate) rebuild_reason: String,
}
