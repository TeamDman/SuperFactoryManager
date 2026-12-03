use super::minecraft_download::MinecraftDownload;
use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct MinecraftDownloads {
    pub(crate) client: MinecraftDownload,
    pub(crate) server: MinecraftDownload,
    #[facet(default)]
    pub(crate) client_mappings: Option<MinecraftDownload>,
    #[facet(default)]
    pub(crate) server_mappings: Option<MinecraftDownload>,
}
