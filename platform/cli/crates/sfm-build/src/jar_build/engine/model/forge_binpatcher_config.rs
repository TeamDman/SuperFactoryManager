use facet::Facet;

#[derive(Debug, Default, Facet)]
pub(crate) struct ForgeBinpatcherConfig {
    #[facet(default)]
    pub(crate) version: Option<String>,
}
