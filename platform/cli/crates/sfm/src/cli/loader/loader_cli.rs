use super::LoaderListArgs;
use facet::Facet;
use figue as args;
use sfm_build::jar_build::MinecraftToolchainEnvironment;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use std::path::Path;

/// Arguments for Prism loader metadata commands.
#[derive(Facet, Debug)]
pub struct LoaderArgs {
    /// Loader subcommand.
    #[facet(args::subcommand)]
    pub command: LoaderCommand,
}

impl LoaderArgs {
    /// # Errors
    ///
    /// Returns an error if the selected loader command fails.
    pub fn invoke(
        self,
        host: &MinecraftToolchainEnvironment,
        invocation_dir: &Path,
        app_home: &AppHome,
        cache_home: &CacheHome,
    ) -> eyre::Result<()> {
        self.command
            .invoke(host, invocation_dir, app_home, cache_home)
    }
}

/// Prism loader metadata commands
#[derive(Facet, Debug)]
#[repr(u8)]
pub enum LoaderCommand {
    /// List pinned, recommended, and latest Prism loader versions for selected projections or worktrees
    List(LoaderListArgs),
}

impl LoaderCommand {
    /// # Errors
    ///
    /// This function will return an error if loader metadata cannot be listed.
    pub fn invoke(
        self,
        host: &MinecraftToolchainEnvironment,
        invocation_dir: &Path,
        app_home: &AppHome,
        cache_home: &CacheHome,
    ) -> eyre::Result<()> {
        match self {
            LoaderCommand::List(args) => args.invoke(host, invocation_dir, app_home, cache_home),
        }
    }
}
