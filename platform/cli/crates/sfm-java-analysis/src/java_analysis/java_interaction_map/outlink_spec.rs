use super::JavaInteractionActionDraftOutput;

pub(super) struct OutlinkSpec {
    pub(super) source_region_id: String,
    pub(super) destination_region_id: String,
    pub(super) destination_query: Option<String>,
    pub(super) relation_kind: String,
    pub(super) reason: String,
    pub(super) confidence: String,
    pub(super) completeness: String,
    pub(super) recommended_projection: String,
    pub(super) action_drafts: Vec<JavaInteractionActionDraftOutput>,
}
