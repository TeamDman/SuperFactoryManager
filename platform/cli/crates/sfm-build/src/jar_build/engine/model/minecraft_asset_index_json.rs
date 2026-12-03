use super::minecraft_asset_object::MinecraftAssetObject;
use facet::Facet;
use std::collections::BTreeMap;

#[derive(Debug, Facet)]
pub(crate) struct MinecraftAssetIndexJson {
    #[facet(default)]
    pub(crate) objects: BTreeMap<String, MinecraftAssetObject>,
}
