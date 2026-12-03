use facet::Facet;

#[derive(Debug, Default, Facet)]
pub(crate) struct McpPatchData {
    #[facet(default)]
    pub(crate) client: Option<String>,
    #[facet(default)]
    pub(crate) joined: Option<String>,
    #[facet(default)]
    pub(crate) server: Option<String>,
}

impl McpPatchData {
    pub(crate) fn has_any_patch_root(&self) -> bool {
        self.client.is_some() || self.joined.is_some() || self.server.is_some()
    }
}
