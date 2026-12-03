use crate::discovery::InstanceHealth;
use facet::Facet;

/// One observed instance descriptor and its discovery status.
#[derive(Clone, Debug, Facet)]
pub struct DiscoveredInstanceOutput {
    pub descriptor_path: String,
    pub health: InstanceHealth,
    pub detail: String,
    pub default_target: bool,
    pub instance_id: String,
    pub process_id: u32,
    pub sfm_version: String,
    pub minecraft_version: String,
    pub focused: bool,
    pub focus_seen: bool,
    pub last_focus_epoch_millis: i64,
    pub current_screen: String,
    pub world_label: String,
    pub capabilities: Vec<String>,
}
