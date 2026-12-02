use super::JavaInteractionActionDraftOutput;
use facet::Facet;

pub const JAVA_INTERACTION_OUTLINK_SCHEMA: &str = "sfm.outlink/1";

#[derive(Facet, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct JavaInteractionOutlinkOutput {
    pub schema: String,
    pub id: String,
    pub source_region_id: String,
    pub destination_region_id: String,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub destination_query: Option<String>,
    pub relation_kind: String,
    pub intent: String,
    pub provider_id: String,
    pub provider_generation: u64,
    pub reason: String,
    pub confidence: String,
    pub completeness: String,
    pub recommended_projection: String,
    pub action_drafts: Vec<JavaInteractionActionDraftOutput>,
    pub provenance: String,
}
