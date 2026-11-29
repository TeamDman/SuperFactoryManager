use super::DependencySourceProviderListArgs;
use super::dependency_source_workspace::DependencySourceWorkspace;
use crate::cancellation::CancellationToken;
use crate::paths::AppHome;
use crate::paths::CacheHome;
use facet::Facet;
use figue as args;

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
