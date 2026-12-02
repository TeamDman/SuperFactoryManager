use super::super::build_execution::execution_context::ExecutionContext;
use super::asset_index::acquire_checked_asset_index;
use super::minecraft_asset_download::minecraft_asset_downloads;
use super::minecraft_asset_download::prepare_minecraft_asset;
use super::minecraft_asset_prepare_stats::MinecraftAssetPrepareStats;
use super::minecraft_assets::MinecraftAssets;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::jar_build::engine::MinecraftAssetIndex;
use crate::jar_build::engine::MinecraftVersionJson;
use crate::jar_build::engine::frozen_asset_index_name;
use crate::jar_build::engine::read_json_file;
use crate::source_projection;
use eyre::Context as _;
use rayon::prelude::IntoParallelRefIterator as _;
use rayon::prelude::ParallelIterator as _;
use reqwest::blocking::Client;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering as AtomicOrdering;

#[expect(
    clippy::too_many_lines,
    reason = "Asset preparation follows the Minecraft version manifest shape linearly."
)]
#[tracing::instrument(
    target = ENGINE_TRACE_TARGET,
    level = "info",
    skip_all,
    fields(mc = %context.plan.minecraft_version)
)]
pub(in crate::jar_build::engine::engine_run) fn prepare_minecraft_assets(
    context: &ExecutionContext<'_>,
) -> eyre::Result<MinecraftAssets> {
    context.bail_if_cancelled()?;
    let client = Client::builder()
        .user_agent("sfm-propagate-changes/no-gradle-toolchain")
        .build()
        .wrap_err("Failed to create HTTP client")?;
    let version_json: MinecraftVersionJson = {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
            "prepare_minecraft_assets_read_version_json",
            path = %context.plan.minecraft.version_json.cache_path.display()
        )
        .entered();
        read_json_file(&context.plan.minecraft.version_json.cache_path)?
    };
    let asset_index = version_json
        .asset_index
        .ok_or_else(|| eyre::eyre!("Minecraft version JSON missing assetIndex"))?;
    let MinecraftAssetIndex {
        id: index_id,
        url: index_url,
        sha1: index_sha1,
        size: index_size,
    } = asset_index;
    source_projection::checked_path::validate_relative_path(&index_id)?;
    eyre::ensure!(
        !index_id.contains('/'),
        "Asset index id must be one component"
    );
    let assets_root = context.plan.minecraft_assets_dir.clone();
    let checked_index_name = frozen_asset_index_name(&index_id, &index_sha1)?;
    let index_path = assets_root
        .join("indexes")
        .join(format!("{checked_index_name}.json"));
    let index_json = {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
            "prepare_minecraft_assets_download_index",
            index_id = index_id.as_str(),
            path = %index_path.display()
        )
        .entered();
        acquire_checked_asset_index(
            context.plan.cache_owner.as_deref(),
            &context.cancellation_token,
            &client,
            &index_url,
            &index_path,
            &index_sha1,
            index_size,
            || context.plan.recheck_named_inputs(),
        )?
    };
    context.bail_if_cancelled()?;
    context.assert_allowed_input(&index_path)?;
    let objects = index_json.objects;
    let total_assets = objects.len();
    let assets = {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
            "prepare_minecraft_assets_collect_unique",
            total = total_assets
        )
        .entered();
        minecraft_asset_downloads(&assets_root, &objects)?
    };
    let unique_assets = assets.len();
    let stats = {
        let _span = tracing::debug_span!(target: ENGINE_TRACE_TARGET,
            "prepare_minecraft_assets_download_objects",
            unique_assets,
            workers = rayon::current_num_threads()
        )
        .entered();
        let checked = AtomicUsize::new(0);
        let downloaded = AtomicUsize::new(0);
        let stats = assets
            .par_iter()
            .map(|asset| {
                let asset_downloaded = prepare_minecraft_asset(context, &client, asset)?;
                let checked = checked.fetch_add(1, AtomicOrdering::Relaxed) + 1;
                if asset_downloaded {
                    let downloaded = downloaded.fetch_add(1, AtomicOrdering::Relaxed) + 1;
                    if downloaded.is_multiple_of(100) {
                        tracing::info!(target: ENGINE_TRACE_TARGET,
                            "Downloaded {downloaded} missing Minecraft assets ({checked}/{unique_assets})"
                        );
                    }
                }
                Ok(MinecraftAssetPrepareStats {
                    checked: 1,
                    downloaded: usize::from(asset_downloaded),
                })
            })
            .collect::<Vec<eyre::Result<_>>>()
            .into_iter()
            .collect::<eyre::Result<Vec<_>>>()?;
        stats
            .into_iter()
            .fold(MinecraftAssetPrepareStats::default(), |mut total, stats| {
                total.checked += stats.checked;
                total.downloaded += stats.downloaded;
                total
            })
    };
    let downloaded = stats.downloaded;
    if downloaded > 0 {
        tracing::info!(target: ENGINE_TRACE_TARGET,
            "Downloaded {downloaded} Minecraft assets into {}",
            assets_root.display()
        );
    }
    tracing::info!(target: ENGINE_TRACE_TARGET,
        asset_index = index_id.as_str(),
        checked = stats.checked,
        downloaded,
        total = total_assets,
        unique_assets,
        workers = rayon::current_num_threads(),
        assets_root = %assets_root.display(),
        "minecraft_assets_prepared"
    );

    Ok(MinecraftAssets {
        root: assets_root,
        index_id: checked_index_name,
    })
}
