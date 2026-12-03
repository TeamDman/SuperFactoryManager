use facet::Facet;

/// The result of invoking a registered action, including any structured action payload.
#[derive(Debug, Facet)]
pub struct InvokeOutput {
    pub schema: String,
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
