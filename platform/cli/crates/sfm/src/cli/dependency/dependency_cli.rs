use super::DependencyAddArgs;
use super::DependencyArtifactArgs;
use super::DependencyComponentArgs;
use super::DependencyListArgs;
use super::DependencyRefreshArgs;
use super::DependencyRemoveArgs;
use super::DependencyShowArgs;
use super::DependencySourceArgs;
use crate::cli::InvocationHomes;
use crate::cli::projection_selector::resolve_projection_root;
use crate::cli::workspace_target_selection::WorkspaceTargetSelection;
use facet::Facet;
use figue as args;
use sfm_build::jar_build::engine::select_branch_source_cache_with_home;
use sfm_build::jar_build::engine::select_project_source_cache_with_home;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::CacheHome;
use sfm_core::paths::InvocationDirectory;
use std::path::Path;

#[derive(Facet, Debug)]
pub struct DependencyArgs {
    #[facet(args::subcommand)]
    pub command: DependencyCommand,
}

impl DependencyArgs {
    /// # Errors
    ///
    /// Returns an error if the selected dependency command fails.
    pub fn invoke(
        self,
        cancellation_token: CancellationToken,
        invocation_dir: &Path,
        homes: &InvocationHomes,
    ) -> eyre::Result<()> {
        let app_home = homes.app_home();
        match self.command {
            DependencyCommand::Source(args) => {
                args.invoke(&cancellation_token, invocation_dir, homes)
            }
            DependencyCommand::Artifact(DependencyArtifactArgs {
                command: super::DependencyArtifactCommand::Import(args),
            }) => args.invoke(
                &cancellation_token,
                &InvocationDirectory::new(invocation_dir)?,
                homes.available_cache_home(),
            ),
            other => {
                let selected = match other.target_selection()? {
                    WorkspaceTargetSelection::Branch(branch) => {
                        select_branch_source_cache_with_home(
                            &branch,
                            None,
                            homes.available_cache_home(),
                            &cancellation_token,
                            app_home,
                        )?
                    }
                    WorkspaceTargetSelection::Projection {
                        selector,
                        repo_root,
                    } => {
                        let project_root = resolve_projection_root(
                            &selector,
                            repo_root.as_deref(),
                            invocation_dir,
                            app_home,
                        )?;
                        select_project_source_cache_with_home(
                            &project_root,
                            None,
                            homes.available_cache_home(),
                            &cancellation_token,
                        )?
                    }
                };
                other.invoke(cancellation_token, invocation_dir, selected.home(), homes)
            }
        }
    }
}

#[derive(Facet, Debug)]
#[repr(u8)]
pub enum DependencyCommand {
    /// Add and resolve a schema v3 dependency declaration.
    Add(DependencyAddArgs),
    /// Inspect or update locked dependency artifacts.
    Artifact(DependencyArtifactArgs),
    /// Add or inspect components of an existing dependency.
    Component(DependencyComponentArgs),
    /// List logical dependencies from the schema v4 lockfile.
    List(DependencyListArgs),
    /// Remove a non-platform dependency or component.
    Remove(DependencyRemoveArgs),
    /// Explicitly reacquire remote dependency artifacts and update derived checks.
    Refresh(DependencyRefreshArgs),
    /// Show one logical dependency and its components.
    Show(DependencyShowArgs),
    /// Configure, inspect, or acquire dependency sources.
    Source(DependencySourceArgs),
}

impl DependencyCommand {
    fn target_selection(&self) -> eyre::Result<WorkspaceTargetSelection> {
        match self {
            Self::Add(args) => WorkspaceTargetSelection::from_cli(
                args.branch.clone(),
                args.projection.clone(),
                args.repo_root.clone(),
            ),
            Self::Artifact(args) => match &args.command {
                super::dependency_artifact_cli::DependencyArtifactCommand::Accept(args) => {
                    WorkspaceTargetSelection::from_cli(
                        args.branch.clone(),
                        args.projection.clone(),
                        args.repo_root.clone(),
                    )
                }
                super::dependency_artifact_cli::DependencyArtifactCommand::Import(_) => {
                    unreachable!("project import selects its own catalog-owned cache")
                }
            },
            Self::Component(args) => match &args.command {
                super::dependency_component_cli::DependencyComponentCommand::Add(args) => {
                    WorkspaceTargetSelection::from_cli(
                        args.branch.clone(),
                        args.projection.clone(),
                        args.repo_root.clone(),
                    )
                }
            },
            Self::List(args) => WorkspaceTargetSelection::from_cli(
                args.branch.clone(),
                args.projection.clone(),
                args.repo_root.clone(),
            ),
            Self::Remove(args) => WorkspaceTargetSelection::from_cli(
                args.branch.clone(),
                args.projection.clone(),
                args.repo_root.clone(),
            ),
            Self::Refresh(args) => WorkspaceTargetSelection::from_cli(
                args.branch.clone(),
                args.projection.clone(),
                args.repo_root.clone(),
            ),
            Self::Show(args) => WorkspaceTargetSelection::from_cli(
                args.branch.clone(),
                args.projection.clone(),
                args.repo_root.clone(),
            ),
            Self::Source(_) => {
                unreachable!("source commands select their own context")
            }
        }
    }

    /// # Errors
    ///
    /// Returns an error if the selected dependency command fails.
    pub fn invoke(
        self,
        cancellation_token: CancellationToken,
        invocation_dir: &Path,
        cache_home: &CacheHome,
        homes: &InvocationHomes,
    ) -> eyre::Result<()> {
        let app_home = homes.app_home();
        match self {
            Self::Add(args) => args.invoke(
                &cancellation_token,
                invocation_dir,
                cache_home,
                app_home,
                homes.discovery(),
            ),
            Self::Artifact(args) => {
                args.invoke(&cancellation_token, invocation_dir, cache_home, app_home)
            }
            Self::Component(args) => {
                args.invoke(&cancellation_token, invocation_dir, cache_home, app_home)
            }
            Self::List(args) => {
                args.invoke(cancellation_token, invocation_dir, cache_home, app_home)
            }
            Self::Remove(args) => {
                args.invoke(&cancellation_token, invocation_dir, cache_home, app_home)
            }
            Self::Refresh(args) => args.invoke(
                &cancellation_token,
                invocation_dir,
                cache_home,
                app_home,
                homes.discovery(),
            ),
            Self::Show(args) => {
                args.invoke(cancellation_token, invocation_dir, cache_home, app_home)
            }
            Self::Source(args) => args.invoke(&cancellation_token, invocation_dir, homes),
        }
    }
}
