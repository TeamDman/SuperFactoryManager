use super::mcp_data::McpData;
use super::mcp_function::McpFunction;
use super::mcp_steps::McpSteps;
use facet::Facet;
use std::collections::BTreeMap;

#[derive(Debug, Default, Facet)]
pub(crate) struct McpConfigJson {
    #[facet(default)]
    pub(crate) data: McpData,
    #[facet(default)]
    pub(crate) steps: McpSteps,
    #[facet(default)]
    pub(crate) functions: BTreeMap<String, McpFunction>,
    #[facet(default)]
    pub(crate) libraries: BTreeMap<String, Vec<String>>,
}
