use facet::Facet;

#[derive(Debug, Default, Facet)]
pub(crate) struct McpStep {
    #[facet(default)]
    pub(crate) name: Option<String>,
    #[facet(rename = "type", default)]
    pub(crate) step_type: Option<String>,
}
