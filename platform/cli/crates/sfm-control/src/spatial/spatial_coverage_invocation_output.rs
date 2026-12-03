use crate::protocol::SfmControlInvokeClientActionResult;
use facet::Facet;

/// The selected game response to a coverage action.
#[derive(Debug, Facet)]
pub struct SpatialCoverageInvocationOutput {
    pub instance_id: String,
    pub process_id: u32,
    pub request_id: String,
    pub canonical_action: String,
    pub result_code: i32,
    pub feedback: Vec<String>,
    pub structured_result_present: bool,
    pub structured_result_schema: String,
    pub structured_result_json: String,
    pub resulting_screen_present: bool,
    pub resulting_screen: String,
    pub workspace_present: bool,
    pub workspace_panel_count: u32,
}

impl From<SfmControlInvokeClientActionResult> for SpatialCoverageInvocationOutput {
    fn from(result: SfmControlInvokeClientActionResult) -> Self {
        Self {
            instance_id: result.instance_id,
            process_id: result.process_id,
            request_id: result.request_id,
            canonical_action: result.canonical_action,
            result_code: result.result_code,
            feedback: result.feedback,
            structured_result_present: result.structured_result_present,
            structured_result_schema: result.structured_result_schema,
            structured_result_json: result.structured_result_json,
            resulting_screen_present: result.resulting_screen_present,
            resulting_screen: result.resulting_screen,
            workspace_present: result.workspace_present,
            workspace_panel_count: result.workspace_panel_count,
        }
    }
}
