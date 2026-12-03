use super::DiscoveredInstanceOutput;
use facet::Facet;

/// A snapshot of discovered instances and the default selection, if any.
#[derive(Debug, Facet)]
pub struct InstanceListOutput {
    pub schema: String,
    pub descriptor_dir: String,
    pub default_instance_present: bool,
    pub default_instance_id: String,
    pub selection_reason: String,
    pub live_count: usize,
    pub instances: Vec<DiscoveredInstanceOutput>,
}
