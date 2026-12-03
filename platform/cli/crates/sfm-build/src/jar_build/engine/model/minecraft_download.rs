use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct MinecraftDownload {
    pub(crate) url: String,
}
