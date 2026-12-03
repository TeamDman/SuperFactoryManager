use facet::Facet;

#[derive(Debug, Default, Facet)]
pub(crate) struct McpFunction {
    #[facet(default)]
    pub(crate) version: Option<String>,
    #[facet(default)]
    pub(crate) args: Vec<String>,
    #[facet(default)]
    pub(crate) jvmargs: Vec<String>,
    #[facet(default)]
    pub(crate) repo: Option<String>,
}

impl McpFunction {
    pub(crate) fn has_declared_config(&self) -> bool {
        self.version
            .as_deref()
            .is_some_and(|version| !version.is_empty())
            || !self.args.is_empty()
            || !self.jvmargs.is_empty()
            || self.repo.as_deref().is_some_and(|repo| !repo.is_empty())
    }
}
