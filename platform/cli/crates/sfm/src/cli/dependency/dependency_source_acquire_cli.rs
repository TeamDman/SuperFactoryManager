use super::DependencySourceSelectionArgs;
use super::dependency_source_workspace::DependencySourceWorkspace;
use crate::cli::InvocationHomes;
use facet::Facet;
use figue as args;
use sfm_build::branch_selector::BranchSelector;
use sfm_build::dependency_sources::DependencySourceProviderSelector;
use sfm_build::dependency_sources::SourceProviderFilter;
use sfm_build::dependency_sources::acquire_selected_sources;
use sfm_build::dependency_sources::acquisition_targets;
use sfm_build::jar_build::Parallelism;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::CacheHome;
use sfm_core::terminal_output::stdout_line;
use std::io;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct DependencySourceAcquireArgs {
    /// Dependency or dependency/component to acquire. Omit only with `--all`.
    #[facet(default, args::positional)]
    pub target: Option<String>,
    /// Acquire the first matching declared provider for every dependency component.
    #[facet(default = false, args::named)]
    pub all: bool,
    /// Built-in provider kind. Defaults to `any`.
    #[facet(default, args::named)]
    pub provider: Option<DependencySourceProviderSelector>,
    /// Stable provider ID, for selecting among providers of the same kind.
    #[facet(default, args::named)]
    pub provider_id: Option<String>,
    /// Run independent source acquisitions in parallel. Bare `--parallel` defaults to 10 workers.
    #[facet(default, args::named)]
    pub parallel: Option<Option<usize>>,
    #[facet(default, flatten)]
    pub selection: DependencySourceSelectionArgs,
    /// Exact JDK for catalog-owned platform source production.
    #[facet(default, args::named)]
    pub java_home: Option<PathBuf>,
}

impl DependencySourceAcquireArgs {
    pub(super) fn invoke(
        self,
        cancellation_token: &CancellationToken,
        workspace: &DependencySourceWorkspace<'_>,
        cache_home: &CacheHome,
        homes: &InvocationHomes,
    ) -> eyre::Result<()> {
        let Self {
            target,
            all,
            provider,
            provider_id,
            parallel,
            java_home,
            ..
        } = self;
        cancellation_token.bail_if_cancelled()?;
        let inventory = workspace.load_inventory(cache_home, homes.app_home())?;
        let branch = match workspace {
            DependencySourceWorkspace::Branch(branch) => (*branch).clone(),
            DependencySourceWorkspace::Project(_) => {
                BranchSelector(inventory.target.branch.0.clone())
            }
        };
        let filter = SourceProviderFilter::new(provider, provider_id)?;
        let parallelism = Parallelism::from_cli(parallel)?;
        let targets = acquisition_targets(&inventory, target.as_deref(), all, &filter)?;
        acquire_selected_sources(
            &inventory,
            &targets,
            &branch,
            parallelism,
            cancellation_token,
            sfm_build::dependency_sources::SourceAcquisitionEnvironment {
                app_home: homes.app_home(),
                host: homes.host(),
                java_trust: homes.java_trust(),
                java_home: java_home.as_deref(),
            },
            &mut io::stdout(),
        )?;
        for target in &targets {
            for root in target.searchable_roots(&inventory)? {
                stdout_line(format!(
                    "{} {}: {}",
                    target.identity(),
                    target.provider_id(),
                    root.display()
                ))?;
            }
        }
        Ok(())
    }
}
