use crate::cli::workspace_target_selection::WorkspaceTargetSelection;
use facet::Facet;
use figue as args;
use sfm_build::branch_selector::BranchSelector;
use sfm_core::paths::AppHome;
use std::path::Path;
use std::path::PathBuf;

/// Arguments for listing tracked server directories.
#[derive(Facet, Debug)]
pub struct ServerListArgs {
    /// Glob pattern for tracked server directories.
    #[facet(default, args::positional)]
    pub glob: Option<String>,

    /// Legacy branch selector used to choose tracked server Minecraft versions.
    #[facet(default, args::named)]
    pub branch: Option<BranchSelector>,

    /// Projection key or glob from `projections.json` (for example `sfm-4.35.0/*`).
    #[facet(default, args::named)]
    pub projection: Option<String>,

    /// Repository containing `projections.json`; defaults to the current SFM Git checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,

    /// Filter matched targets to the locally cached popular Minecraft versions (`sfm curseforge popular list`).
    #[facet(default = false, args::named)]
    pub popular: bool,
}

impl ServerListArgs {
    /// # Errors
    ///
    /// Returns an error if tracked servers cannot be read or the target selector is invalid.
    pub fn invoke(self, invocation_dir: &Path, app_home: &AppHome) -> eyre::Result<()> {
        let glob = self.glob.unwrap_or_else(|| "*".to_string());
        let selection =
            WorkspaceTargetSelection::from_cli(self.branch, self.projection, self.repo_root)?;
        super::server_cli::list_servers(&glob, selection, self.popular, invocation_dir, app_home)
    }
}
