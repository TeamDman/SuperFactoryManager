use super::DependencySourceProviderListArgs;
use super::dependency_source_workspace::DependencySourceWorkspace;
use facet::Facet;
use figue as args;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;

#[derive(Facet, Debug)]
pub struct DependencySourceProviderArgs {
    #[facet(args::subcommand)]
    pub command: DependencySourceProviderCommand,
}

#[derive(Facet, Debug)]
#[repr(u8)]
pub enum DependencySourceProviderCommand {
    /// List configured source providers without network or cache writes.
    List(DependencySourceProviderListArgs),
}

impl DependencySourceProviderArgs {
    pub(super) fn invoke(
        self,
        cancellation_token: &CancellationToken,
        workspace: &DependencySourceWorkspace<'_>,
        cache_home: &CacheHome,
        app_home: &AppHome,
    ) -> eyre::Result<()> {
        match self.command {
            DependencySourceProviderCommand::List(args) => {
                args.invoke(cancellation_token, workspace, cache_home, app_home)
            }
        }
    }
}
