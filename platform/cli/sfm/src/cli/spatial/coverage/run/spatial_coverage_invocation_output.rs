use facet::Facet;

#[derive(Debug, Facet)]
#[allow(clippy::struct_excessive_bools)]
pub(super) struct SpatialCoverageInvocationOutput {
    pub(super) instance_id: String,
    pub(super) process_id: u32,
    pub(super) request_id: String,
    pub(super) canonical_action: String,
    pub(super) result_code: i32,
    pub(super) feedback: Vec<String>,
    pub(super) structured_result_present: bool,
    pub(super) structured_result_schema: String,
    pub(super) structured_result_json: String,
    pub(super) resulting_screen_present: bool,
    pub(super) resulting_screen: String,
    pub(super) workspace_present: bool,
    pub(super) workspace_panel_count: u32,
}
