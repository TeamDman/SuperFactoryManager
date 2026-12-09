use crate::cli::workspace_target_selection::WorkspaceTargetSelection;
use facet::Facet;
use figue as args;
use sfm_build::branch_selector::BranchSelector;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_core::paths::AppHome;
use std::ffi::OsStr;
use std::path::Path;
use std::path::PathBuf;

/// Arguments for launching tracked servers.
#[derive(Facet, Debug)]
pub struct ServerLaunchArgs {
    /// Legacy branch selector used to choose tracked server Minecraft versions.
    #[facet(default, args::named)]
    pub branch: Option<BranchSelector>,

    /// Projection key or glob from `projections.json` (for example `sfm-4.35.0/*`).
    #[facet(default, args::named)]
    pub projection: Option<String>,

    /// Repository containing `projections.json`; defaults to the current SFM Git checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,

    /// Exact-major JDK home for all selected servers. Without this, use unpinned local JDK discovery; tracked servers have no branch lockfile context.
    #[facet(default, args::named)]
    pub java_home: Option<PathBuf>,
}

impl ServerLaunchArgs {
    /// # Errors
    ///
    /// Returns an error if selected tracked servers cannot be launched.
    pub fn invoke(
        self,
        host: &MinecraftToolchainEnvironment,
        invocation_dir: &Path,
        app_home: &AppHome,
        search_path: &OsStr,
    ) -> eyre::Result<()> {
        let selection =
            WorkspaceTargetSelection::from_cli(self.branch, self.projection, self.repo_root)?;
        super::server_cli::launch_servers(
            host,
            selection,
            self.java_home.as_deref(),
            invocation_dir,
            app_home,
            search_path,
        )
    }
}
