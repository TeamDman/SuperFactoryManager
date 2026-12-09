use super::DependencyAddArgs;
use super::dependency_add_cli::add_component;
use super::dependency_add_cli::http_fetcher;
use super::dependency_context::load_inventory;
use crate::cli::workspace_target_selection::WorkspaceTargetSelection;
use facet::Facet;
use figue as args;
use sfm_build::branch_selector::BranchSelector;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use sfm_core::terminal_output::stdout_line;
use sfm_lockfile::toolchain_lockfile_schema::version::v3::ArtifactTreatmentV3;
use sfm_lockfile::toolchain_lockfile_schema::version::v3::DependencyScopeV3;
use std::path::Path;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct DependencyComponentAddArgs {
    /// Existing logical dependency ID.
    #[facet(args::positional)]
    pub dependency: String,
    /// Stable component ID.
    #[facet(args::positional)]
    pub component: String,
    /// Catalog projection key to update (e.g. `sfm-4.35.0/mc-1.21.1`).
    #[facet(default, args::named)]
    pub projection: Option<String>,
    /// Repository containing the core templates; defaults to the current SFM Git checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Branch selector to update. Must match exactly one worktree.
    #[facet(default, args::named)]
    pub branch: Option<BranchSelector>,
    /// Exact Maven coordinate (`group:artifact:version[:classifier][@extension]`).
    #[facet(args::named)]
    pub maven: String,
    /// Semantic scope. Repeat for every required scope.
    #[facet(args::named)]
    pub(crate) scope: Vec<DependencyScopeV3>,
    /// Configured repository ID. When omitted, each configured repository is tried.
    #[facet(default, args::named)]
    pub repository: Option<String>,
    /// Artifact treatment. Defaults to loader-managed-mod.
    #[facet(default, args::named)]
    pub(crate) artifact_treatment: Option<ArtifactTreatmentV3>,
    /// Loader-compatible Maven range used for Jar-in-Jar sharing.
    #[facet(default, args::named)]
    pub(crate) bundle_accepted_version_range: Option<String>,
    /// Exact version recorded in Jar-in-Jar metadata. Defaults to the Maven coordinate version.
    #[facet(default, args::named)]
    pub(crate) bundle_artifact_version: Option<String>,
    /// Whether nested classes use Minecraft obfuscated names.
    #[facet(default, args::named)]
    pub(crate) bundle_is_obfuscated: bool,
}

impl DependencyComponentAddArgs {
    /// # Errors
    ///
    /// Returns an error when resolution, validation, cache writing, or lockfile writing fails.
    pub fn invoke(
        self,
        cancellation_token: &CancellationToken,
        invocation_dir: &Path,
        cache_home: &CacheHome,
        app_home: &AppHome,
    ) -> eyre::Result<()> {
        cancellation_token.bail_if_cancelled()?;
        let selection = WorkspaceTargetSelection::from_cli(
            self.branch.clone(),
            self.projection.clone(),
            self.repo_root.clone(),
        )?;
        let inventory = load_inventory(selection, invocation_dir, cache_home, app_home)?;
        let add_args = DependencyAddArgs {
            id: self.dependency,
            projection: self.projection,
            repo_root: self.repo_root,
            branch: self.branch,
            maven: Some(self.maven),
            curseforge_project: None,
            curseforge_file: None,
            kind: None,
            role: None,
            curseforge_api_key: None,
            curseforge_token: None,
            curseforge_op_secret: None,
            scope: self.scope,
            repository: self.repository,
            artifact_treatment: self.artifact_treatment,
            bundle_accepted_version_range: self.bundle_accepted_version_range,
            bundle_artifact_version: self.bundle_artifact_version,
            bundle_is_obfuscated: self.bundle_is_obfuscated,
            display_name: None,
            project_url: None,
            notes: None,
        };
        let report = add_component(
            inventory,
            &add_args,
            &self.component,
            cancellation_token,
            &http_fetcher()?,
        )?;
        stdout_line(format!(
            "Added {}/{}: {} from {} ({})",
            report.dependency_id,
            report.component_id,
            report.coordinate,
            report.repository_id,
            report.hash
        ))?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "dependency_component_add_tests.rs"]
mod tests;
