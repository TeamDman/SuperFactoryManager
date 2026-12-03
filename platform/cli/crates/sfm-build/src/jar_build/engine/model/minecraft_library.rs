use super::minecraft_library_downloads::MinecraftLibraryDownloads;
use crate::jar_build::library_rule::LibraryRule;
use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct MinecraftLibrary {
    #[facet(default)]
    pub(crate) rules: Vec<LibraryRule>,
    #[facet(default)]
    pub(crate) downloads: Option<MinecraftLibraryDownloads>,
}
