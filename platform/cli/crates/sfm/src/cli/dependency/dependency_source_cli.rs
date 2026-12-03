use super::DependencySourceAcquireArgs;
use super::DependencySourceCacheArgs;
use super::DependencySourceConfigureArgs;
use super::DependencySourceProviderArgs;
use super::DependencySourceSearchArgs;
use super::DependencySourceSelectionArgs;
use super::dependency_source_workspace::DependencySourceWorkspace;
use crate::cli::InvocationHomes;
use facet::Facet;
use figue as args;
use sfm_build::jar_build::engine::select_branch_source_cache_with_home;
use sfm_build::jar_build::engine::select_project_source_cache_with_home;
use sfm_core::cancellation::CancellationToken;
use std::path::Path;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct DependencySourceArgs {
    /// Guarded source-cache override; defaults to the configured SFM cache root.
    #[facet(default, args::named)]
    pub cache_root: Option<PathBuf>,
    #[facet(args::subcommand)]
    pub command: DependencySourceCommand,
}

#[derive(Facet, Debug)]
#[repr(u8)]
pub enum DependencySourceCommand {
    /// Acquire source trees from already locked provider metadata.
    Acquire(DependencySourceAcquireArgs),
    /// Configure and lock source-provider intent and evidence.
    Configure(DependencySourceConfigureArgs),
    /// Search already acquired source roots without fetching or generating sources.
    Search(DependencySourceSearchArgs),
    /// Inspect configured source providers.
    Provider(DependencySourceProviderArgs),
    /// Inspect or explicitly maintain managed source caches.
    Cache(DependencySourceCacheArgs),
}

impl DependencySourceArgs {
    pub(crate) fn invoke(
        self,
        cancellation_token: &CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<()> {
        let selection = self.command.selection_args().selection()?;
        let app_home = homes.app_home();
        let workspace = selection.workspace(invocation_dir, app_home)?;
        let cache_home = homes.available_cache_home();
        let selected = match &workspace {
            DependencySourceWorkspace::Branch(branch) => select_branch_source_cache_with_home(
                branch,
                self.cache_root.as_deref(),
                cache_home,
                cancellation_token,
                app_home,
            )?,
            DependencySourceWorkspace::Project(project_root) => {
                select_project_source_cache_with_home(
                    project_root,
                    self.cache_root.as_deref(),
                    cache_home,
                    cancellation_token,
                )?
            }
        };
        let cache_home = selected.home();
        match self.command {
            DependencySourceCommand::Acquire(args) => {
                args.invoke(cancellation_token, &workspace, cache_home, homes)
            }
            DependencySourceCommand::Configure(args) => args.invoke(
                homes.host(),
                cancellation_token,
                &workspace,
                cache_home,
                app_home,
            ),
            DependencySourceCommand::Search(args) => {
                let project_cache_override = match &workspace {
                    DependencySourceWorkspace::Branch(_) => None,
                    DependencySourceWorkspace::Project(_) => self.cache_root.as_deref(),
                };
                args.invoke(
                    cancellation_token,
                    &workspace,
                    &selection,
                    cache_home,
                    app_home,
                    project_cache_override,
                )
            }
            DependencySourceCommand::Provider(args) => {
                args.invoke(cancellation_token, &workspace, cache_home, app_home)
            }
            DependencySourceCommand::Cache(args) => args.invoke(&workspace, cache_home, app_home),
        }
    }
}

impl DependencySourceCommand {
    fn selection_args(&self) -> &DependencySourceSelectionArgs {
        match self {
            Self::Acquire(args) => &args.selection,
            Self::Configure(args) => &args.selection,
            Self::Search(args) => &args.selection,
            Self::Provider(args) => match &args.command {
                super::DependencySourceProviderCommand::List(args) => &args.selection,
            },
            Self::Cache(args) => match &args.command {
                super::dependency_source_cache_cli::DependencySourceCacheCommand::Audit(args) => {
                    &args.selection
                }
                super::dependency_source_cache_cli::DependencySourceCacheCommand::Cleanup(args) => {
                    &args.selection
                }
            },
        }
    }
}

#[cfg(test)]
#[path = "dependency_source_cli_tests.rs"]
mod tests;
