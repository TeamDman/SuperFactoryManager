use super::mcp_step::McpStep;
use facet::Facet;

#[derive(Debug, Default, Facet)]
pub(crate) struct McpSteps {
    #[facet(default)]
    pub(crate) joined: Vec<McpStep>,
}
