#![allow(clippy::doc_markdown)]

//! https://docs.curseforge.com/rest-api/#get-mod
//! https://support.curseforge.com/support/solutions/articles/9000197321-curseforge-api
//! https://www.curseforge.com/minecraft/mc-mods/super-factory-manager Project ID - 306935

use eyre::Context;
use reqwest::blocking::multipart;
use sfm_build::curseforge::CurseforgeGameVersion;
use sfm_build::curseforge::CurseforgeHttpClient;
use sfm_build::curseforge::CurseforgeProjectFileId;
use sfm_build::curseforge::CurseforgeProjectFileItem;
use sfm_build::curseforge::CurseforgeProjectFileListEnvelope;
use sfm_build::curseforge::CurseforgeProjectId;
use sfm_build::curseforge::CurseforgeUploadResponse;
use sfm_build::curseforge::UploadMetadata;
use sfm_core::branch_targets::MinecraftVersion;
use sfm_core::paths::AppHome;
use std::collections::BTreeSet;
use std::fs::read_to_string;
use tracing::debug;

pub(super) const CURSEFORGE_API_ROOT: &str = "https://minecraft.curseforge.com/api";
pub(super) const CURSEFORGE_CORE_API_ROOT: &str = "https://api.curseforge.com/v1";
pub(super) const CURSEFORGE_DEFAULT_PROJECT_FILE: &str = "curseforge_project_id.txt";
pub(super) const CURSEFORGE_DEFAULT_PROJECT_ID: u64 = 306_935;
pub(super) const POPULAR_DOWNLOAD_THRESHOLD: u64 = 1_000;

pub(super) fn get_default_project_id(app_home: &AppHome) -> eyre::Result<CurseforgeProjectId> {
    let path = app_home.file_path(CURSEFORGE_DEFAULT_PROJECT_FILE);
    if !path.exists() {
        return Ok(CurseforgeProjectId(CURSEFORGE_DEFAULT_PROJECT_ID));
    }

    let content = read_to_string(&path)
        .wrap_err_with(|| format!("Failed to read default project file: {}", path.display()))?;

    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Ok(CurseforgeProjectId(CURSEFORGE_DEFAULT_PROJECT_ID));
    }

    trimmed
        .parse::<u64>()
        .map(CurseforgeProjectId)
        .wrap_err_with(|| format!("Invalid project id in default project file: '{trimmed}'"))
}

pub(crate) fn resolve_project_id(
    project: Option<u64>,
    app_home: &AppHome,
) -> eyre::Result<CurseforgeProjectId> {
    match project {
        Some(project_id) => Ok(CurseforgeProjectId(project_id)),
        None => get_default_project_id(app_home),
    }
}

pub(super) fn fetch_project_files(
    client: &CurseforgeHttpClient,
    project_id: CurseforgeProjectId,
    credential_source: &str,
) -> eyre::Result<Vec<CurseforgeProjectFileItem>> {
    let url = format!("{CURSEFORGE_CORE_API_ROOT}/mods/{project_id}/files");
    let response = client
        .get(&url)?
        .send()
        .wrap_err_with(|| format!("Failed to query project files: {url}"))?;

    let status = response.status();
    let body = response
        .text()
        .wrap_err("Failed to read project files response")?;
    debug!(body, url, ?status);

    if !status.is_success() {
        if status == reqwest::StatusCode::FORBIDDEN {
            eyre::bail!(
                "CurseForge project files API failed (403 Forbidden) using credential from: {credential_source}.\n\
                 Ensure this is a CurseForge Core API key (x-api-key), not the upload token.\n\
                 Use curseforge auth login --purpose discovery --ttl 20m, or an explicit Core API key."
            );
        }

        eyre::bail!("CurseForge project files API failed ({status}): {body}",);
    }

    if let Ok(items) = facet_json::from_str::<Vec<CurseforgeProjectFileItem>>(&body) {
        return Ok(items);
    }

    let envelope: CurseforgeProjectFileListEnvelope =
        facet_json::from_str(&body).wrap_err("Failed to parse project files response JSON")?;
    Ok(envelope.data)
}

pub(crate) fn latest_two_release_files_for_mc<'a>(
    files: &'a [CurseforgeProjectFileItem],
    mc_version: &MinecraftVersion,
) -> Vec<&'a CurseforgeProjectFileItem> {
    let mut release_files = files
        .iter()
        .filter(|file| {
            file.game_versions
                .iter()
                .any(|version| version == mc_version.as_str())
        })
        .filter_map(|file| {
            let version = historical_mod_version_parts(file)?;
            Some((version, file))
        })
        .collect::<Vec<_>>();

    release_files.sort_by(|(left_version, left_file), (right_version, right_file)| {
        right_version
            .cmp(left_version)
            .then_with(|| right_file.id.cmp(&left_file.id))
    });

    let mut latest_files = Vec::new();
    let mut seen_versions = BTreeSet::new();
    for (version, file) in release_files {
        if !seen_versions.insert(version) {
            continue;
        }
        latest_files.push(file);
        if latest_files.len() == 2 {
            break;
        }
    }

    latest_files
}

fn historical_mod_version_parts(file: &CurseforgeProjectFileItem) -> Option<Vec<u32>> {
    historical_mod_version(file).and_then(|version| parse_dotted_u32_version(&version))
}

fn parse_dotted_u32_version(version: &str) -> Option<Vec<u32>> {
    let mut parts = Vec::new();
    for part in version.split('.') {
        parts.push(part.parse().ok()?);
    }
    (!parts.is_empty()).then_some(parts)
}

fn parse_mod_version_from_release_name(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if let Some(without_jar) = trimmed.strip_suffix(".jar") {
        let version = without_jar.rsplit('-').next()?;
        if version
            .chars()
            .all(|character| character.is_ascii_digit() || character == '.')
        {
            return Some(version.to_string());
        }
    }

    if let Some((_, remainder)) = trimmed.rsplit_once('v') {
        let version = remainder.trim();
        if version
            .chars()
            .all(|character| character.is_ascii_digit() || character == '.')
        {
            return Some(version.to_string());
        }
    }

    None
}

fn historical_mod_version(file: &CurseforgeProjectFileItem) -> Option<String> {
    file.file_name
        .as_deref()
        .and_then(parse_mod_version_from_release_name)
        .or_else(|| {
            file.display_name
                .as_deref()
                .and_then(parse_mod_version_from_release_name)
        })
}

pub(crate) fn upload_project_file_bytes(
    client: &CurseforgeHttpClient,
    project_id: CurseforgeProjectId,
    file_name: &str,
    jar_bytes: Vec<u8>,
    metadata: &UploadMetadata,
) -> eyre::Result<CurseforgeProjectFileId> {
    let metadata_json =
        facet_json::to_string(metadata).wrap_err("Failed to encode upload metadata JSON")?;

    let file_part = multipart::Part::bytes(jar_bytes)
        .file_name(file_name.to_owned())
        .mime_str("application/java-archive")
        .wrap_err("Failed to construct CurseForge JAR upload part")?;
    let form = multipart::Form::new()
        .text("metadata", metadata_json)
        .part("file", file_part);

    let url = format!("{CURSEFORGE_API_ROOT}/projects/{project_id}/upload-file");
    let response = client
        .post(&url)?
        .multipart(form)
        .send()
        .wrap_err_with(|| format!("Failed to upload jar to CurseForge: {file_name}"))?;

    let status = response.status();
    let body = response
        .text()
        .wrap_err("Failed to read upload response from CurseForge")?;

    if !status.is_success() {
        eyre::bail!("CurseForge upload failed for {file_name} ({status}): {body}");
    }

    let parsed: CurseforgeUploadResponse =
        facet_json::from_str(&body).wrap_err("Failed to parse upload response JSON")?;
    Ok(parsed.id)
}

pub(crate) fn fetch_game_versions(
    client: &CurseforgeHttpClient,
) -> eyre::Result<Vec<CurseforgeGameVersion>> {
    let url = format!("{CURSEFORGE_API_ROOT}/game/versions");
    let response = client
        .get(&url)?
        .send()
        .wrap_err_with(|| format!("Failed to query game versions: {url}"))?;

    let status = response.status();
    let body = response
        .text()
        .wrap_err("Failed to read game versions response")?;

    debug!(body, url, ?status);

    if !status.is_success() {
        eyre::bail!("CurseForge game versions API failed ({status}): {body}");
    }

    facet_json::from_str(&body).wrap_err("Failed to parse game versions response JSON")
}
