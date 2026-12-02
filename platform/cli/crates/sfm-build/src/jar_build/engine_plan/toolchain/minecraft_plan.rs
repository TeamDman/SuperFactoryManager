use crate::cancellation::CancellationToken;
use crate::jar_build::ArtifactId;
use crate::jar_build::ArtifactPurpose;
use crate::jar_build::engine::MinecraftPlan;
use crate::jar_build::engine::MinecraftVersionJson;
use crate::jar_build::engine::MojangVersionManifest;
use crate::jar_build::engine::VERSION_MANIFEST_URL;
use crate::jar_build::engine::engine_mappings_compare_artifacts::download_to_path;
use crate::jar_build::engine::engine_mappings_compare_artifacts::plain_artifact;
use crate::jar_build::engine::engine_mappings_compare_artifacts::read_json_file;
use crate::jar_build::engine::native_cache_root::NativeCacheRoot;
use eyre::Result;
use reqwest::blocking::Client;
use std::fs;
use std::path::Path;

pub(in crate::jar_build::engine::engine_plan) fn resolve_minecraft_plan(
    cache_owner: Option<&NativeCacheRoot>,
    minecraft_cache: &Path,
    client: &Client,
    minecraft_version: &str,
    cancellation_token: &CancellationToken,
) -> Result<MinecraftPlan> {
    cancellation_token.bail_if_cancelled()?;
    fs::create_dir_all(minecraft_cache)?;
    let metadata_cache = minecraft_cache.join("metadata");
    fs::create_dir_all(&metadata_cache)?;
    let manifest_path = metadata_cache.join("version_manifest_v2.json");
    download_to_path(
        cache_owner,
        cancellation_token,
        client,
        VERSION_MANIFEST_URL,
        &manifest_path,
    )?;
    cancellation_token.bail_if_cancelled()?;
    let manifest: MojangVersionManifest = read_json_file(&manifest_path)?;
    let version_url = manifest
        .versions
        .iter()
        .find_map(|version| (version.id == minecraft_version).then_some(version.url.as_str()))
        .ok_or_else(|| {
            eyre::eyre!("Minecraft version {minecraft_version} not found in Mojang manifest")
        })?;

    let version_cache = minecraft_cache.join("versions").join(minecraft_version);
    fs::create_dir_all(&version_cache)?;
    let version_json_path = version_cache.join("version.json");
    download_to_path(
        cache_owner,
        cancellation_token,
        client,
        version_url,
        &version_json_path,
    )?;
    cancellation_token.bail_if_cancelled()?;
    let version_json: MinecraftVersionJson = read_json_file(&version_json_path)?;
    let libraries_count = version_json.libraries.len();

    Ok(MinecraftPlan {
        version_manifest: Some(plain_artifact(
            ArtifactId::from("minecraft-version-manifest"),
            VERSION_MANIFEST_URL,
            manifest_path,
            ArtifactPurpose::from("Minecraft version discovery"),
        )?),
        version_json: plain_artifact(
            ArtifactId::from("minecraft-version-json"),
            version_url,
            version_json_path,
            ArtifactPurpose::from("Minecraft libraries and downloads"),
        )?,
        client_jar_url: version_json.downloads.client.url,
        server_jar_url: version_json.downloads.server.url,
        client_mappings_url: version_json
            .downloads
            .client_mappings
            .map(|download| download.url),
        server_mappings_url: version_json
            .downloads
            .server_mappings
            .map(|download| download.url),
        libraries_count,
        authenticated_inputs: None,
    })
}
