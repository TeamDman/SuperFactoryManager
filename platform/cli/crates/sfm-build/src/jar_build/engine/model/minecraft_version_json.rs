use super::minecraft_asset_index::MinecraftAssetIndex;
use super::minecraft_downloads::MinecraftDownloads;
use super::minecraft_library::MinecraftLibrary;
use facet::Facet;

#[derive(Debug, Facet)]
pub(crate) struct MinecraftVersionJson {
    pub(crate) downloads: MinecraftDownloads,
    #[facet(default)]
    pub(crate) libraries: Vec<MinecraftLibrary>,
    #[facet(rename = "assetIndex", default)]
    pub(crate) asset_index: Option<MinecraftAssetIndex>,
}

/// Test witness for the existing compiler parser's ordinary-library ordering.
#[cfg(test)]
pub(crate) fn original_minecraft_library_paths(text: &str) -> eyre::Result<Vec<String>> {
    let metadata: MinecraftVersionJson = facet_json::from_str(text)?;
    Ok(metadata
        .libraries
        .into_iter()
        .filter_map(|entry| entry.downloads.and_then(|value| value.artifact))
        .map(|artifact| artifact.path)
        .collect())
}
