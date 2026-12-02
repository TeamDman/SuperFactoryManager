use super::super::build_execution::execution_context::ExecutionContext;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::MinecraftAssetObject;
use crate::jar_build::engine::download_to_path_overwrite_with_expected_hash;
use crate::jar_build::engine::existing_file_matches_hash;
use crate::jar_build::hash::ContentHash;
use reqwest::blocking::Client;
use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug)]
pub(super) struct MinecraftAssetDownload {
    hash: ContentHash,
    path: PathBuf,
    url: String,
}

pub(super) fn minecraft_asset_downloads(
    assets_root: &Path,
    objects: &BTreeMap<String, MinecraftAssetObject>,
) -> eyre::Result<Vec<MinecraftAssetDownload>> {
    let mut assets = BTreeMap::new();
    for object in objects.values() {
        let hash = object.hash;
        let hash_hex = hash.hex();
        let prefix = hash_hex
            .get(..2)
            .ok_or_else(|| eyre::eyre!("Minecraft asset hash is too short: {hash}"))?;
        let key = hash.to_string();
        if assets.contains_key(&key) {
            continue;
        }
        assets.insert(
            key,
            MinecraftAssetDownload {
                hash,
                path: assets_root.join("objects").join(prefix).join(&hash_hex),
                url: format!("https://resources.download.minecraft.net/{prefix}/{hash_hex}"),
            },
        );
    }
    Ok(assets.into_values().collect())
}

pub(super) fn prepare_minecraft_asset(
    context: &ExecutionContext<'_>,
    client: &Client,
    asset: &MinecraftAssetDownload,
) -> eyre::Result<bool> {
    let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
        "prepare_minecraft_asset",
        hash = %asset.hash,
        path = %asset.path.display()
    )
    .entered();
    context.bail_if_cancelled()?;
    if existing_file_matches_hash(&asset.path, &asset.hash)? {
        context.assert_allowed_input(&asset.path)?;
        return Ok(false);
    }
    download_to_path_overwrite_with_expected_hash(
        context.plan.cache_owner.as_deref(),
        &context.cancellation_token,
        client,
        &asset.url,
        &asset.path,
        true,
        &asset.hash,
    )?;
    context.assert_allowed_input(&asset.path)?;
    Ok(true)
}
