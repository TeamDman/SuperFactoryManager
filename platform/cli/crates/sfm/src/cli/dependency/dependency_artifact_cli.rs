use super::DependencyArtifactAcceptArgs;
use super::DependencyArtifactImportArgs;
use facet::Facet;
use figue as args;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use std::path::Path;

#[derive(Facet, Debug)]
pub struct DependencyArtifactArgs {
    #[facet(args::subcommand)]
    pub command: DependencyArtifactCommand,
}

impl DependencyArtifactArgs {
    /// # Errors
    ///
    /// Returns an error when the selected artifact operation fails.
    pub fn invoke(
        self,
        cancellation_token: &CancellationToken,
        invocation_dir: &Path,
        cache_home: &CacheHome,
        app_home: &AppHome,
    ) -> eyre::Result<()> {
        match self.command {
            DependencyArtifactCommand::Accept(args) => {
                args.invoke(cancellation_token, invocation_dir, cache_home, app_home)
            }
            DependencyArtifactCommand::Import(_) => {
                unreachable!("project import selects its own catalog-owned cache")
            }
        }
    }
}

#[derive(Facet, Debug)]
#[repr(u8)]
pub enum DependencyArtifactCommand {
    /// Accept the current bytes and hash for a locked dependency component.
    Accept(DependencyArtifactAcceptArgs),
    /// Admit a user-supplied exact source-built JAR and pinned producer receipt.
    Import(DependencyArtifactImportArgs),
}
