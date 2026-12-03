use super::minecraft_library_artifact::MinecraftLibraryArtifact;
use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct MinecraftLibraryDownloads {
    #[facet(default)]
    pub(crate) artifact: Option<MinecraftLibraryArtifact>,
}
