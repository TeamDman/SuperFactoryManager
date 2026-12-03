use facet::Facet;
use figue as args;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::InvocationDirectory;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct CacheMigrateForgeArgs {
    /// Existing Minecraft projection that owns the cached outputs.
    #[facet(args::named)]
    pub project_root: PathBuf,
    /// The generation's retained native-project/<generation>/state/last-plan.json.
    #[facet(args::named)]
    pub previous_plan: PathBuf,
    /// Installed, archive-keyed JDK to compare with an older explicit Java home.
    #[facet(default, args::named)]
    pub pinned_jdk_home: Option<PathBuf>,
    /// Current Maven cache root when the retained plan's downloads have moved.
    #[facet(default, args::named)]
    pub maven_cache: Option<PathBuf>,
    /// Destination selected by named builds. Defaults to the checkout’s native cache root.
    #[facet(default, args::named)]
    pub cache_root: Option<PathBuf>,
}
impl CacheMigrateForgeArgs {
    #[cfg(windows)]
    pub(crate) fn invoke(
        self,
        directory: &InvocationDirectory<'_>,
        cancel: &CancellationToken,
    ) -> eyre::Result<()> {
        use sfm_build::jar_build::engine::migrate_forge_cache;
        use sfm_core::terminal_output::stdout_line;
        let pinned = self
            .pinned_jdk_home
            .as_deref()
            .map(|p| directory.resolve(p))
            .transpose()?;
        let maven = self
            .maven_cache
            .as_deref()
            .map(|p| directory.resolve(p))
            .transpose()?;
        let target = self
            .cache_root
            .as_deref()
            .map(|p| directory.resolve(p))
            .transpose()?;
        let (added, existing) = migrate_forge_cache(
            &directory.resolve(&self.project_root)?,
            &directory.resolve(&self.previous_plan)?,
            pinned.as_deref(),
            maven.as_deref(),
            target.as_deref(),
            cancel,
        )?;
        stdout_line(format!(
            "Migrated {added} Forge dependency recipes, {existing} already present"
        ))
    }
    #[cfg(not(windows))]
    pub(crate) fn invoke(
        self,
        _: &InvocationDirectory<'_>,
        _: &CancellationToken,
    ) -> eyre::Result<()> {
        eyre::bail!("This migration reads the Windows Forge v1 cache layout")
    }
}
