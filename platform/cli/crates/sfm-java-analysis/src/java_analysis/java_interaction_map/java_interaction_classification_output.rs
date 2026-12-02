use super::JavaInteractionClassificationStatus;
use facet::Facet;

#[derive(Facet, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct JavaInteractionClassificationOutput {
    pub region_id: String,
    pub status: JavaInteractionClassificationStatus,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub reason_code: Option<String>,
    pub navigation_outlink_ids: Vec<String>,
    pub contextual_action_ids: Vec<String>,
}
