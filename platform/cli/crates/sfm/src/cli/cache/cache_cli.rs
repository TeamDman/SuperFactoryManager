use super::CacheCheckForgeArgs;
use super::CacheCleanArgs;
use super::CacheDoctorArgs;
use super::CacheInvalidateArgs;
use super::CacheMigrateForgeArgs;
use super::CacheMigrateNeoformArgs;
use super::CacheOpenArgs;
use super::CachePathArgs;
use super::CacheReportArgs;
use super::CacheRootArgs;
use super::CacheVerifyJdkArgs;
use super::CacheVerifyRemapsArgs;
use crate::cli::InvocationHomes;
use facet::Facet;
use figue as args;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::InvocationDirectory;

/// Arguments for cache directory commands.
#[derive(Facet, Debug)]
pub struct CacheArgs {
    /// Cache subcommand.
    #[facet(args::subcommand)]
    pub command: CacheCommand,
}

impl CacheArgs {
    /// # Errors
    ///
    /// Returns an error if the selected cache command fails.
    pub fn invoke_in(
        self,
        invocation_dir: &InvocationDirectory<'_>,
        homes: &InvocationHomes,
        cancel: &CancellationToken,
    ) -> eyre::Result<()> {
        self.command.invoke_in(invocation_dir, homes, cancel)
    }
}

/// Cache directory commands
#[derive(Facet, Debug)]
#[repr(u8)]
pub enum CacheCommand {
    /// Show the cache directory path
    Path(CachePathArgs),
    /// Show or persist the shared toolchain cache root
    Root(CacheRootArgs),
    /// Report checkout expectations and possible unused entries without deleting anything
    Report(CacheReportArgs),
    /// Full checksum and extracted-tree audit of the selected pinned JBRSDK.
    VerifyJdk(CacheVerifyJdkArgs),
    /// Full immutable output audit of managed dependency remaps.
    VerifyRemaps(CacheVerifyRemapsArgs),
    /// Check that a named Windows development build can open all its Forge dependencies without running producers.
    CheckForge(CacheCheckForgeArgs),
    /// Verify cached Minecraft dependencies against their recorded hashes.
    Doctor(CacheDoctorArgs),
    /// Retire one dependency recipe so its next use rebuilds it.
    Invalidate(CacheInvalidateArgs),
    /// Adopt completed Windows Forge dependencies from a previous native build.
    MigrateForge(CacheMigrateForgeArgs),
    /// Name existing `NeoForm` cache generations by recipe, platform and JDK.
    MigrateNeoform(CacheMigrateNeoformArgs),
    /// Open the cache directory in the file explorer
    Open(CacheOpenArgs),
    /// Clean the platform cache and keep automatic logs
    Clean(CacheCleanArgs),
}

impl CacheCommand {
    /// # Errors
    ///
    /// This function will return an error if the operation fails.
    pub fn invoke_in(
        self,
        invocation_dir: &InvocationDirectory<'_>,
        homes: &InvocationHomes,
        cancel: &CancellationToken,
    ) -> eyre::Result<()> {
        match self {
            CacheCommand::Path(args) => args.invoke(homes.cache_home()?),
            CacheCommand::Root(args) => args.invoke_in(invocation_dir, homes),
            CacheCommand::Report(args) => args.invoke(homes.available_cache_home()),
            CacheCommand::VerifyJdk(args) => {
                args.invoke(invocation_dir, homes.available_cache_home())
            }
            CacheCommand::VerifyRemaps(args) => args.invoke(homes.available_cache_home()),
            CacheCommand::CheckForge(args) => args.invoke(invocation_dir, homes, cancel),
            CacheCommand::Doctor(args) => args.invoke(invocation_dir, cancel),
            CacheCommand::Invalidate(args) => args.invoke(invocation_dir, cancel),
            CacheCommand::MigrateForge(args) => args.invoke(invocation_dir, cancel),
            CacheCommand::MigrateNeoform(args) => args.invoke(invocation_dir, cancel),
            CacheCommand::Open(args) => args.invoke(homes.cache_home()?),
            CacheCommand::Clean(args) => args.invoke(homes.selected_cache_home()?),
        }
    }
}
