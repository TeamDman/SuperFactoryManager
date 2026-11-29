use crate::discovery::DiscoveredInstanceOutput;
use facet::Facet;

#[derive(Debug, Facet)]
pub(super) struct InstanceListOutput {
    pub(super) schema: String,
    pub(super) descriptor_dir: String,
    pub(super) default_instance_present: bool,
    pub(super) default_instance_id: String,
    pub(super) selection_reason: String,
    pub(super) live_count: usize,
    pub(super) instances: Vec<DiscoveredInstanceOutput>,
}
