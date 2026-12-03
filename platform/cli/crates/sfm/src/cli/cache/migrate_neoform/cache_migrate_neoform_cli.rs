use facet::Facet;
use figue as args;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::InvocationDirectory;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct CacheMigrateNeoformArgs {
    /// Toolchain cache directory containing the `NeoForm` dependency store.
    #[facet(args::named)]
    pub cache_root: PathBuf,
}

impl CacheMigrateNeoformArgs {
    #[cfg(any(windows, target_os = "linux"))]
    pub(crate) fn invoke(
        self,
        invocation: &InvocationDirectory<'_>,
        cancel: &CancellationToken,
    ) -> eyre::Result<()> {
        use sfm_build::jar_build::migrate_neoform_cache;
        use sfm_core::terminal_output::stdout_line;
        use sfm_projection::checked_path::checked_directory;

        let root = checked_directory(&invocation.resolve(&self.cache_root)?)?;
        let migrated = migrate_neoform_cache(&root, cancel)?;
        for (before, after) in &migrated {
            stdout_line(format!("{before} -> {after}"))?;
        }
        stdout_line(format!(
            "Migrated {} NeoForm dependency generations",
            migrated.len()
        ))
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    pub(crate) fn invoke(
        self,
        _: &InvocationDirectory<'_>,
        _: &CancellationToken,
    ) -> eyre::Result<()> {
        eyre::bail!("The NeoForm developer cache supports Windows and Linux")
    }
}
