#![allow(clippy::doc_markdown)]
use super::curseforge_cli::POPULAR_DOWNLOAD_THRESHOLD;
use super::curseforge_cli::fetch_project_files;
use super::curseforge_cli::latest_two_release_files_for_mc;
use super::curseforge_cli::resolve_project_id;
use crate::cli::resolved_catalog_projection::ResolvedCatalogProjection;
use eyre::Context;
use facet::Facet;
use figue as args;
use reqwest::blocking::Client;
use sfm_build::curseforge::CurseforgeApiSecret;
use sfm_build::curseforge::CurseforgeDiscovery;
use sfm_build::curseforge::CurseforgeHttpClient;
use sfm_build::curseforge::CurseforgeProjectFileId;
use sfm_build::curseforge::CurseforgeProjectId;
use sfm_build::popular_minecraft_versions::popular_versions_path;
use sfm_build::popular_minecraft_versions::read_popular_minecraft_versions;
use sfm_core::branch_targets::MinecraftVersion;
use sfm_core::branch_targets::discover_worktree_targets;
use sfm_core::paths::AppHome;
use sfm_projection::core_catalog::CoreCatalog;
use std::collections::BTreeSet;
use std::fmt::Debug;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;
use std::fs::write;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use tracing::info;

const CURSEFORGE_PUBLIC_API_ROOT: &str = "https://www.curseforge.com/api/v1";

/// Arguments for locally cached CurseForge popularity operations.
#[derive(Facet, Debug)]
pub struct CurseforgePopularArgs {
    /// Popularity subcommand.
    #[facet(args::subcommand)]
    pub command: CurseforgePopularCommand,
}

impl CurseforgePopularArgs {
    /// # Errors
    ///
    /// Returns an error if the selected popularity command fails.
    pub fn invoke(
        self,
        invocation_dir: &Path,
        app_home: &AppHome,
        discovery: &CurseforgeDiscovery,
    ) -> eyre::Result<()> {
        self.command.invoke(invocation_dir, app_home, discovery)
    }
}

/// Locally cached CurseForge popularity subcommands.
#[derive(Facet, Debug)]
#[repr(u8)]
pub enum CurseforgePopularCommand {
    /// Add a Minecraft version to the local popular cache.
    Add(CurseforgePopularAddArgs),
    /// Remove a Minecraft version from the local popular cache.
    Remove(CurseforgePopularRemoveArgs),
    /// List the local popular cache.
    List(CurseforgePopularListArgs),
    /// Sync the local popular cache from CurseForge public per-file download counts.
    Sync(CurseforgePopularSyncArgs),
}

impl CurseforgePopularCommand {
    /// # Errors
    ///
    /// Returns an error if the subcommand fails.
    pub fn invoke(
        self,
        invocation_dir: &Path,
        app_home: &AppHome,
        discovery: &CurseforgeDiscovery,
    ) -> eyre::Result<()> {
        match self {
            Self::Add(args) => args.invoke(app_home),
            Self::Remove(args) => args.invoke(app_home),
            Self::List(args) => args.invoke(app_home),
            Self::Sync(args) => args.invoke(invocation_dir, app_home, discovery),
        }
    }
}

/// Arguments for adding a Minecraft version to the local popular cache.
#[derive(Facet, Debug)]
pub struct CurseforgePopularAddArgs {
    /// Minecraft version to mark popular.
    #[facet(args::positional)]
    pub minecraft_version: String,
}

impl CurseforgePopularAddArgs {
    /// # Errors
    ///
    /// Returns an error if the cache cannot be updated.
    pub fn invoke(self, app_home: &AppHome) -> eyre::Result<()> {
        let mut versions = read_popular_minecraft_versions(app_home)?;
        versions.insert(MinecraftVersion::parse(&self.minecraft_version)?);
        write_popular_minecraft_versions(&versions, app_home)?;
        info!("Popular Minecraft versions:");
        print_popular_versions(&versions);
        Ok(())
    }
}

/// Arguments for removing a Minecraft version from the local popular cache.
#[derive(Facet, Debug)]
pub struct CurseforgePopularRemoveArgs {
    /// Minecraft version to unmark popular.
    #[facet(args::positional)]
    pub minecraft_version: String,
}

impl CurseforgePopularRemoveArgs {
    /// # Errors
    ///
    /// Returns an error if the cache cannot be updated.
    pub fn invoke(self, app_home: &AppHome) -> eyre::Result<()> {
        let mut versions = read_popular_minecraft_versions(app_home)?;
        versions.remove(&MinecraftVersion::parse(&self.minecraft_version)?);
        write_popular_minecraft_versions(&versions, app_home)?;
        info!("Popular Minecraft versions:");
        print_popular_versions(&versions);
        Ok(())
    }
}

/// Arguments for listing the local popular cache.
#[derive(Facet, Debug)]
pub struct CurseforgePopularListArgs;

impl CurseforgePopularListArgs {
    /// # Errors
    ///
    /// Returns an error if the cache cannot be read.
    pub fn invoke(self, app_home: &AppHome) -> eyre::Result<()> {
        let versions = read_popular_minecraft_versions(app_home)?;
        if versions.is_empty() {
            info!(
                "No popular Minecraft versions cached. Use `sfm curseforge popular add <version>` or `sync`."
            );
            return Ok(());
        }
        info!("Popular Minecraft versions:");
        print_popular_versions(&versions);
        Ok(())
    }
}

/// Arguments for syncing the local popular cache from CurseForge.
#[derive(Facet)]
pub struct CurseforgePopularSyncArgs {
    /// Optional projection key or glob from projections.json. Defaults to all projections in the current catalog checkout.
    #[facet(default, args::named)]
    pub projection: Option<String>,

    /// Repository containing the core templates; defaults to the current SFM Git checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,

    /// CurseForge project ID (defaults to configured default project).
    #[facet(default, args::named)]
    pub project: Option<u64>,

    /// CurseForge Core API key; if omitted, CURSEFORGE_CORE_API_KEY is used.
    #[facet(default, sensitive, args::named)]
    pub api_key: Option<String>,

    /// Explicit author API token; prefer --op-secret to avoid secrets in shell arguments.
    #[facet(default, sensitive, args::named)]
    pub token: Option<String>,

    /// 1Password secret reference used when token is omitted.
    #[facet(default, args::named)]
    pub op_secret: Option<String>,

    /// Minimum public downloads across the latest two release files for a Minecraft version.
    #[facet(default = POPULAR_DOWNLOAD_THRESHOLD, args::named)]
    pub threshold: u64,
}

impl CurseforgePopularSyncArgs {
    /// # Errors
    ///
    /// Returns an error if CurseForge cannot be queried or the cache cannot be updated.
    pub fn invoke(
        self,
        invocation_dir: &Path,
        app_home: &AppHome,
        discovery: &CurseforgeDiscovery,
    ) -> eyre::Result<()> {
        let target_versions = resolve_sync_minecraft_versions(
            self.projection.as_deref(),
            self.repo_root.as_deref(),
            invocation_dir,
            app_home,
        )?;
        sync_popular_minecraft_versions(
            self.project,
            self.api_key,
            self.token,
            self.op_secret,
            self.threshold,
            target_versions,
            app_home,
            discovery,
        )
    }
}

fn resolve_sync_minecraft_versions(
    projection: Option<&str>,
    repo_root: Option<&Path>,
    invocation_dir: &Path,
    app_home: &AppHome,
) -> eyre::Result<BTreeSet<MinecraftVersion>> {
    if let Some(selector) = projection {
        return ResolvedCatalogProjection::resolve_minecraft_versions(
            selector,
            repo_root,
            invocation_dir,
            app_home,
        )?
        .into_iter()
        .map(|version| MinecraftVersion::parse(&version))
        .collect();
    }
    if repo_root.is_some() {
        return ResolvedCatalogProjection::resolve_minecraft_versions(
            "*",
            repo_root,
            invocation_dir,
            app_home,
        )?
        .into_iter()
        .map(|version| MinecraftVersion::parse(&version))
        .collect();
    }
    if let Ok(loaded) =
        CoreCatalog::load_for_invocation_with_app_home(None, invocation_dir, app_home)
    {
        let mut versions = BTreeSet::new();
        for name in loaded.catalog.matching_glob_projections("*")? {
            let definition = loaded.catalog.entry(name.as_str())?;
            versions.insert(MinecraftVersion::parse(&definition.minecraft_version)?);
        }
        return Ok(versions);
    }
    Ok(discover_worktree_targets(app_home)?
        .into_iter()
        .filter_map(|target| target.mc_version)
        .collect())
}

fn write_popular_minecraft_versions(
    versions: &BTreeSet<MinecraftVersion>,
    app_home: &AppHome,
) -> eyre::Result<()> {
    app_home.ensure_dir()?;
    let path = popular_versions_path(app_home);
    let mut content = String::new();
    content.push_str("# Managed by `sfm curseforge popular`.\n");
    content.push_str("# One Minecraft version per line.\n");
    for version in versions {
        content.push_str(version.as_str());
        content.push('\n');
    }
    write(&path, content)
        .wrap_err_with(|| format!("Failed to write popular cache: {}", path.display()))
}

#[expect(
    clippy::too_many_arguments,
    reason = "Sync forwards the parsed CLI flags, resolved target versions, and invocation context."
)]
fn sync_popular_minecraft_versions(
    project: Option<u64>,
    api_key: Option<String>,
    token: Option<String>,
    op_secret: Option<String>,
    threshold: u64,
    target_versions: BTreeSet<MinecraftVersion>,
    app_home: &AppHome,
    discovery: &CurseforgeDiscovery,
) -> eyre::Result<()> {
    let project_id = resolve_project_id(project, app_home)?;
    let (key, credential_source) =
        CurseforgeApiSecret::resolve_core(discovery, api_key, token, op_secret)?;
    let core_client = CurseforgeHttpClient::new_core_api(key)?;
    let public_client = Client::builder()
        .timeout(Duration::from_mins(2))
        .build()
        .wrap_err("Failed to build CurseForge public API HTTP client")?;
    let files = fetch_project_files(&core_client, project_id, &credential_source)?;

    let mut popular_versions = BTreeSet::new();
    info!("minecraft_version\tpopular_downloads\tfile_id\tfile_name");
    for mc_version in target_versions {
        let candidate_files = latest_two_release_files_for_mc(&files, &mc_version);
        let mut best: Option<(u64, CurseforgeProjectFileId, String)> = None;
        for file in candidate_files {
            let downloads = fetch_public_file_downloads(&public_client, project_id, file.id)?;
            let file_name = file
                .file_name
                .clone()
                .unwrap_or_else(|| "<unknown>".to_string());
            if best
                .as_ref()
                .is_none_or(|(best_downloads, _, _)| downloads > *best_downloads)
            {
                best = Some((downloads, file.id, file_name));
            }
        }

        let Some((downloads, file_id, file_name)) = best else {
            continue;
        };
        info!("{mc_version}\t{downloads}\t{file_id}\t{file_name}");
        if downloads >= threshold {
            popular_versions.insert(mc_version);
        }
    }

    write_popular_minecraft_versions(&popular_versions, app_home)?;
    info!("Synced popular Minecraft versions with threshold {threshold}:");
    print_popular_versions(&popular_versions);
    Ok(())
}

fn fetch_public_file_downloads(
    client: &Client,
    project_id: CurseforgeProjectId,
    file_id: CurseforgeProjectFileId,
) -> eyre::Result<u64> {
    let url = format!("{CURSEFORGE_PUBLIC_API_ROOT}/mods/{project_id}/files/{file_id}");
    let response = client
        .get(&url)
        .send()
        .wrap_err_with(|| format!("Failed to query public CurseForge file: {url}"))?;
    let status = response.status();
    let body = response
        .text()
        .wrap_err("Failed to read public CurseForge file response")?;
    if !status.is_success() {
        eyre::bail!("CurseForge public file API failed ({status}): {body}");
    }
    let envelope: CurseforgePublicFileEnvelope =
        facet_json::from_str(&body).wrap_err("Failed to parse public CurseForge file response")?;
    Ok(envelope.data.total_downloads)
}

fn print_popular_versions(versions: &BTreeSet<MinecraftVersion>) {
    for version in versions {
        info!("{version}");
    }
}

#[derive(Facet)]
struct CurseforgePublicFileEnvelope {
    data: CurseforgePublicFile,
}

#[derive(Facet)]
struct CurseforgePublicFile {
    #[facet(rename = "totalDownloads")]
    total_downloads: u64,
}

impl Debug for CurseforgePopularSyncArgs {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("CurseforgePopularSyncArgs")
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::resolve_sync_minecraft_versions;
    use sfm_core::branch_targets::MinecraftVersion;
    use sfm_core::paths::AppHome;
    use sfm_projection::core_catalog::write_project_catalog_fixture;
    use std::collections::BTreeSet;
    use std::path::Path;

    #[test]
    fn resolves_sync_minecraft_versions_from_catalog_projections() -> eyre::Result<()> {
        let dir = tempfile::tempdir()?;
        let checkout = dir.path().join("checkout");
        gix::init(&checkout)?;
        write_project_catalog_fixture(&checkout, "sfm-4.35.0/mc-1.21.1", "1.21.1")?;
        let app_home = AppHome(dir.path().join("app-home"));

        let discovered = resolve_sync_minecraft_versions(None, None, &checkout, &app_home)?;
        let expected = BTreeSet::from([MinecraftVersion::parse("1.21.1")?]);
        assert_eq!(discovered, expected);

        let selected = resolve_sync_minecraft_versions(
            Some("sfm-4.35.0/*"),
            Some(Path::new("checkout")),
            dir.path(),
            &app_home,
        )?;
        assert_eq!(selected, expected);
        Ok(())
    }
}
