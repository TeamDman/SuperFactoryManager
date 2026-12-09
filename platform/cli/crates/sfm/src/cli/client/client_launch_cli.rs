use crate::cli::workspace_target_selection::WorkspaceTargetSelection;
use facet::Facet;
use figue as args;
use sfm_build::branch_selector::BranchSelector;
use sfm_core::paths::AppHome;
use std::path::Path;
use std::path::PathBuf;

/// Arguments for launching tracked Prism client instances.
#[derive(Facet, Debug)]
pub struct ClientLaunchArgs {
    /// Legacy branch selector used to choose tracked client Minecraft versions.
    #[facet(default, args::named)]
    pub branch: Option<BranchSelector>,

    /// Projection key or glob from `projections.json` (for example `sfm-4.35.0/*`).
    #[facet(default, args::named)]
    pub projection: Option<String>,

    /// Repository containing `projections.json`; defaults to the current SFM Git checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
}

impl ClientLaunchArgs {
    /// # Errors
    ///
    /// Returns an error if selected tracked clients cannot be launched.
    pub fn invoke(self, invocation_dir: &Path, app_home: &AppHome) -> eyre::Result<()> {
        let selection =
            WorkspaceTargetSelection::from_cli(self.branch, self.projection, self.repo_root)?;
        super::client_cli::launch_clients(selection, invocation_dir, app_home)
    }
}
