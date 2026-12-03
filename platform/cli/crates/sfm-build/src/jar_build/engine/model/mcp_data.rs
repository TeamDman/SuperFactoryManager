use super::mcp_patch_data::McpPatchData;
use facet::Facet;

#[derive(Debug, Default, Facet)]
pub(crate) struct McpData {
    #[facet(default)]
    pub(crate) mappings: Option<String>,
    #[facet(default)]
    pub(crate) inject: Option<String>,
    #[facet(default)]
    pub(crate) patches: Option<McpPatchData>,
}
