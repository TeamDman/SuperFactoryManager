use crate::cli::workspace_target_selection::WorkspaceTargetSelection;
use facet::Facet;
use figue as args;
use sfm_build::branch_selector::BranchSelector;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_build::prism::PrismLoaderSelection;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use std::path::Path;
use std::path::PathBuf;

/// Arguments for synchronizing Prism Launcher SFM verification instances.
#[derive(Facet, Debug)]
pub struct ClientSyncArgs {
    /// Legacy branch selector used to choose Minecraft versions to synchronize.
    #[facet(default, args::named)]
    pub branch: Option<BranchSelector>,

    /// Projection key or glob from `projections.json` (for example `sfm-4.35.0/*`).
    #[facet(default, args::named)]
    pub projection: Option<String>,

    /// Repository containing `projections.json`; defaults to the current SFM Git checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,

    /// Loader version source to write into Prism metadata.
    #[facet(default = PrismLoaderSelection::Pinned, args::named)]
    pub loader: PrismLoaderSelection,

    /// Explicit exact-major JDK home for the Prism runtime, overriding a target lockfile pin.
    #[facet(default, args::named)]
    pub java_home: Option<PathBuf>,
}

impl ClientSyncArgs {
    /// # Errors
    ///
    /// Returns an error if configured instances cannot be created, tracked, or updated.
    pub fn invoke(
        self,
        host: &MinecraftToolchainEnvironment,
        invocation_dir: &Path,
        app_home: &AppHome,
        cache_home: &CacheHome,
    ) -> eyre::Result<()> {
        let selection =
            WorkspaceTargetSelection::from_cli(self.branch, self.projection, self.repo_root)?;
        super::client_cli::sync_clients(
            host,
            selection,
            self.loader,
            self.java_home.as_deref(),
            invocation_dir,
            app_home,
            cache_home,
        )
    }
}
