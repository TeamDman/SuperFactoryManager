#![allow(clippy::doc_markdown)]

use super::curseforge_cli::fetch_game_versions;
use crate::cli::resolved_catalog_projection::ResolvedCatalogProjection;
use crate::cli::workspace_target_selection::WorkspaceTargetSelection;
use facet::Facet;
use figue as args;
use sfm_build::branch_selector::BranchSelector;
use sfm_build::curseforge::CurseforgeApiSecret;
use sfm_build::curseforge::CurseforgeHttpClient;
use sfm_build::curseforge::CurseforgeVersionRow;
use sfm_core::branch_targets::MinecraftVersion;
use sfm_core::branch_targets::select_required_minecraft_versions;
use sfm_core::paths::AppHome;
use sfm_core::worktree::parse_version;
use std::collections::BTreeSet;
use std::fmt::Debug;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;
use std::path::Path;
use std::path::PathBuf;
use tracing::info;

/// Arguments for listing Minecraft game versions from CurseForge.
#[derive(Facet)]
pub struct CurseforgeMinecraftVersionListArgs {
    /// Projection key or glob from projections.json.
    #[facet(default, args::named)]
    pub projection: Option<String>,

    /// Repository containing the core templates; defaults to the current SFM Git checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,

    /// Branch selector expression.
    #[facet(default, args::named)]
    pub branch: Option<BranchSelector>,

    /// CurseForge API token (optional for this endpoint).
    #[facet(default, sensitive, args::named)]
    pub token: Option<String>,

    /// Explicit author token reference; no implicit environment or 1Password lookup.
    #[facet(default, args::named)]
    pub op_secret: Option<String>,
}

impl CurseforgeMinecraftVersionListArgs {
    /// # Errors
    ///
    /// Returns an error if Minecraft versions cannot be queried.
    pub fn invoke(self, invocation_dir: &Path, app_home: &AppHome) -> eyre::Result<()> {
        let selection =
            WorkspaceTargetSelection::from_cli(self.branch, self.projection, self.repo_root)?;
        list_minecraft_versions(
            selection,
            self.token,
            self.op_secret,
            invocation_dir,
            app_home,
        )
    }
}

fn resolve_selected_versions(
    selection: WorkspaceTargetSelection,
    invocation_dir: &Path,
    app_home: &AppHome,
) -> eyre::Result<(String, BTreeSet<MinecraftVersion>)> {
    match selection {
        WorkspaceTargetSelection::Branch(branch) => {
            let branch_query = branch.into_query(app_home)?;
            let versions = select_required_minecraft_versions(&branch_query, app_home)?;
            Ok((format!("--branch '{branch_query}'"), versions))
        }
        WorkspaceTargetSelection::Projection {
            selector,
            repo_root,
        } => {
            let versions = ResolvedCatalogProjection::resolve_minecraft_versions(
                &selector,
                repo_root.as_deref(),
                invocation_dir,
                app_home,
            )?
            .into_iter()
            .map(|version| MinecraftVersion::parse(&version))
            .collect::<eyre::Result<BTreeSet<_>>>()?;
            Ok((format!("--projection '{selector}'"), versions))
        }
    }
}

fn list_minecraft_versions(
    selection: WorkspaceTargetSelection,
    token: Option<String>,
    op_secret: Option<String>,
    invocation_dir: &Path,
    app_home: &AppHome,
) -> eyre::Result<()> {
    let (selector_label, selected_versions) =
        resolve_selected_versions(selection, invocation_dir, app_home)?;
    let token_value = CurseforgeApiSecret::resolve(token, op_secret)?;
    let client = CurseforgeHttpClient::new(&token_value)?;

    let mut rows: Vec<CurseforgeVersionRow> = fetch_game_versions(&client)?
        .into_iter()
        .filter_map(|version| {
            let parsed = parse_version(&version.name)?;
            selected_versions
                .iter()
                .any(|selected| selected.as_str() == version.name)
                .then(|| {
                    (
                        version.id,
                        version.name,
                        version.slug.unwrap_or_default(),
                        parsed,
                    )
                })
        })
        .collect();

    rows.sort_by(|left, right| left.3.cmp(&right.3).then(left.1.cmp(&right.1)));

    if rows.is_empty() {
        info!("No Minecraft game versions matched {selector_label}.");
        return Ok(());
    }

    info!("CurseForge Minecraft versions matching {selector_label}:");
    info!("id\tname\tslug");
    for (id, name, slug, _) in rows {
        info!("{id}\t{name}\t{slug}");
    }

    Ok(())
}

impl Debug for CurseforgeMinecraftVersionListArgs {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("CurseforgeMinecraftVersionListArgs")
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::resolve_selected_versions;
    use crate::cli::workspace_target_selection::WorkspaceTargetSelection;
    use sfm_core::branch_targets::MinecraftVersion;
    use sfm_core::paths::AppHome;
    use sfm_projection::core_catalog::write_project_catalog_fixture;
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    #[test]
    fn resolves_minecraft_versions_from_projection_glob() -> eyre::Result<()> {
        let dir = tempfile::tempdir()?;
        let checkout = dir.path().join("checkout");
        write_project_catalog_fixture(&checkout, "sfm-4.35.0/mc-1.21.1", "1.21.1")?;
        let app_home = AppHome(dir.path().join("app-home"));

        let (label, versions) = resolve_selected_versions(
            WorkspaceTargetSelection::from_cli(
                None,
                Some("sfm-4.35.0/*".to_owned()),
                Some(PathBuf::from("checkout")),
            )?,
            dir.path(),
            &app_home,
        )?;
        assert_eq!(label, "--projection 'sfm-4.35.0/*'");
        assert_eq!(
            versions,
            BTreeSet::from([MinecraftVersion::parse("1.21.1")?])
        );
        Ok(())
    }
}
