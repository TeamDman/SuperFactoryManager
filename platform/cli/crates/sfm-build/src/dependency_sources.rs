use crate::branch_selector::BranchSelector;
use crate::cancellation::CancellationToken;
use crate::dependency_inventory::DependencyInventory;
use crate::dependency_inventory::SourceStatus;
use crate::jar_build;
use crate::jar_build::JavaTrustConfig;
use crate::jar_build::MinecraftToolchainEnvironment;
use crate::jar_build::Parallelism;
use crate::jar_build::SourceOutputCommand;
use crate::jar_build::SourceOutputLayout;
use crate::jar_build::SourceOutputOptions;
use crate::paths::AppHome;
use crate::payload_fetcher::http_fetcher;
use crate::source_decompile::acquire_locked_decompiled_sources;
use crate::source_git::acquire_locked_git_sources;
use crate::source_maven::acquire_locked_maven_sources;
use crate::source_projection::ProjectionName;
use crate::source_projection::sfm_repo_path::SfmRepoPath;
use crate::source_provider::SourceProviderKind;
use crate::source_provider::SourceProviderView;
use crate::toolchain_lockfile_schema;
use crate::toolchain_lockfile_schema::version::v3::DependencyComponentV3;
use crate::toolchain_lockfile_schema::version::v3::DependencyV3;
use crate::toolchain_lockfile_schema::version::v3::SourceProviderV3;
use facet::Facet;
use std::collections::VecDeque;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::thread;

#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum DependencySourceProviderSelector {
    Any,
    MavenSources,
    Git,
    Decompile,
    PlatformPipeline,
}

impl DependencySourceProviderSelector {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::MavenSources => "maven-sources",
            Self::Git => "git",
            Self::Decompile => "decompile",
            Self::PlatformPipeline => "platform-pipeline",
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SourceProviderFilter {
    pub provider: Option<DependencySourceProviderSelector>,
    pub provider_id: Option<String>,
}

impl SourceProviderFilter {
    /// # Errors
    /// Returns an error when both a provider kind and a provider ID are supplied.
    pub fn new(
        provider: Option<DependencySourceProviderSelector>,
        provider_id: Option<String>,
    ) -> eyre::Result<Self> {
        if provider.is_some() && provider_id.is_some() {
            eyre::bail!("Use either --provider or --provider-id, not both.");
        }
        Ok(Self {
            provider,
            provider_id,
        })
    }

    #[must_use]
    pub(crate) fn label(&self) -> &str {
        self.provider_id.as_deref().unwrap_or_else(|| {
            self.provider
                .unwrap_or(DependencySourceProviderSelector::Any)
                .label()
        })
    }

    #[must_use]
    pub(crate) fn matches(&self, provider: &SourceProviderV3) -> bool {
        self.provider_id.as_deref().map_or_else(
            || {
                self.provider
                    .is_none_or(|selector| provider_matches(provider, selector))
            },
            |id| provider_id(provider) == id,
        )
    }

    #[must_use]
    pub(crate) const fn is_constrained(&self) -> bool {
        self.provider.is_some() || self.provider_id.is_some()
    }

    #[must_use]
    pub fn acquire_arguments(&self) -> (Option<DependencySourceProviderSelector>, Option<String>) {
        if let Some(provider_id) = &self.provider_id {
            (None, Some(provider_id.clone()))
        } else {
            (
                Some(
                    self.provider
                        .unwrap_or(DependencySourceProviderSelector::Any),
                ),
                None,
            )
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceProviderSelection {
    AllMatching,
    PreferredMatching,
}

#[derive(Debug, Default, Eq, PartialEq)]
pub struct SourcePreflight {
    pub all_dependencies_selected: bool,
    pub components: Vec<SourceComponentPreflight>,
    pub roots: Vec<SearchableSourceRoot>,
    pub missing: Vec<UnavailableSource>,
}

#[derive(Debug, Eq, PartialEq)]
pub struct SourceComponentPreflight {
    pub target: String,
    pub status: SourceStatus,
    pub preferred_provider: Option<SourceProviderPreflight>,
    pub providers: Vec<SourceProviderPreflight>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceProviderPreflight {
    pub id: String,
    pub kind: SourceProviderKind,
    pub priority: usize,
    pub status: SourceStatus,
    pub searchable_roots: Vec<PathBuf>,
    pub unavailable_reason: Option<String>,
}

impl SourceProviderPreflight {
    fn from_view(view: SourceProviderView<'_>, status: SourceStatus) -> eyre::Result<Self> {
        Ok(Self {
            id: view.id().to_owned(),
            kind: view.kind(),
            priority: view.priority(),
            status,
            searchable_roots: view.searchable_roots()?,
            unavailable_reason: if status == SourceStatus::Acquired {
                None
            } else {
                view.unavailable_reason()?.map(ToOwned::to_owned)
            },
        })
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct SearchableSourceRoot {
    pub identity: String,
    pub provider_id: String,
    pub root: PathBuf,
}

#[derive(Debug, Eq, PartialEq)]
pub struct UnavailableSource {
    pub target: String,
    pub identity: String,
    pub reason: String,
    pub acquirable: bool,
}

pub(crate) fn preferred_provider<'a>(
    inventory: &'a DependencyInventory,
    component: &'a DependencyComponentV3,
    filter: &SourceProviderFilter,
) -> Option<SourceProviderView<'a>> {
    inventory
        .source_providers(component)
        .find(|view| filter.matches(view.definition()))
}

/// # Errors
/// Returns an error if the locked components and their source caches cannot be inspected.
pub fn preflight_sources(
    inventory: &DependencyInventory,
    dependency_filters: &[String],
    filter: &SourceProviderFilter,
    selection: SourceProviderSelection,
) -> eyre::Result<SourcePreflight> {
    for dependency_id in dependency_filters {
        inventory.dependency(dependency_id)?;
    }

    let mut result = SourcePreflight {
        all_dependencies_selected: dependency_filters.is_empty(),
        ..SourcePreflight::default()
    };
    for dependency in inventory.dependencies() {
        if !dependency_filters.is_empty() && !dependency_filters.contains(&dependency.id) {
            continue;
        }
        for component in &dependency.components {
            let target = format!("{}/{}", dependency.id, component.id);
            let declared = inventory.source_providers(component).collect::<Vec<_>>();
            let matching = declared
                .iter()
                .copied()
                .filter(|view| filter.matches(view.definition()))
                .collect::<Vec<_>>();
            if matching.is_empty() {
                if filter.is_constrained() {
                    continue;
                }
                result.components.push(SourceComponentPreflight {
                    target: target.clone(),
                    status: inventory.source_status(component)?,
                    preferred_provider: None,
                    providers: Vec::new(),
                });
                result.missing.push(UnavailableSource {
                    target: target.clone(),
                    identity: target,
                    reason: "no source providers are configured".to_owned(),
                    acquirable: false,
                });
                continue;
            }

            // Evaluate each declared provider once. A managed source status can
            // authenticate a large archive or complete tree, so recomputing it
            // for preferred/selected/component views dominates a warm preflight.
            let statuses = declared
                .iter()
                .map(|view| view.status())
                .collect::<eyre::Result<Vec<_>>>()?;
            let preferred_provider = matching
                .first()
                .copied()
                .map(|view| SourceProviderPreflight::from_view(view, statuses[view.priority()]))
                .transpose()?;
            let selected = match selection {
                SourceProviderSelection::AllMatching => matching.as_slice(),
                SourceProviderSelection::PreferredMatching => &matching[..1],
            };
            let providers = selected
                .iter()
                .copied()
                .map(|view| SourceProviderPreflight::from_view(view, statuses[view.priority()]))
                .collect::<eyre::Result<Vec<_>>>()?;
            for provider in &providers {
                if provider.status == SourceStatus::Acquired {
                    result
                        .roots
                        .extend(provider.searchable_roots.iter().cloned().map(|root| {
                            SearchableSourceRoot {
                                identity: target.clone(),
                                provider_id: provider.id.clone(),
                                root,
                            }
                        }));
                } else {
                    result.missing.push(UnavailableSource {
                        target: target.clone(),
                        identity: format!("{target}/{}", provider.id),
                        reason: provider.status.label().to_owned(),
                        acquirable: true,
                    });
                }
            }
            result.components.push(SourceComponentPreflight {
                target,
                status: SourceStatus::from_provider_statuses(&statuses),
                preferred_provider,
                providers,
            });
        }
    }
    Ok(result)
}

#[derive(Debug)]
pub struct SourceAcquisitionTarget<'a> {
    pub(crate) dependency: &'a DependencyV3,
    pub(crate) component: &'a DependencyComponentV3,
    pub(crate) provider: &'a SourceProviderV3,
}

impl SourceAcquisitionTarget<'_> {
    #[must_use]
    pub fn identity(&self) -> String {
        format!("{}/{}", self.dependency.id, self.component.id)
    }

    #[must_use]
    pub fn provider_id(&self) -> &str {
        provider_id(self.provider)
    }

    /// # Errors
    /// Returns an error if the selected source roots cannot be determined from the dependency inventory.
    pub fn searchable_roots(&self, inventory: &DependencyInventory) -> eyre::Result<Vec<PathBuf>> {
        inventory
            .source_providers(self.component)
            .find(|view| view.id() == self.provider_id())
            .ok_or_else(|| {
                eyre::eyre!(
                    "Selected provider `{}` does not belong to component `{}`",
                    self.provider_id(),
                    self.identity()
                )
            })?
            .searchable_roots()
    }
}

/// # Errors
/// Returns an error if the requested component or provider cannot be resolved.
pub fn acquisition_targets<'a>(
    inventory: &'a DependencyInventory,
    target: Option<&str>,
    all: bool,
    filter: &SourceProviderFilter,
) -> eyre::Result<Vec<SourceAcquisitionTarget<'a>>> {
    if target.is_some() && all {
        eyre::bail!("Use either a dependency target or --all, not both.");
    }
    let components = match target {
        Some(target) => {
            let (dependency, component) = select_component(inventory, target)?;
            vec![(dependency, component)]
        }
        None if all => inventory
            .dependencies()
            .flat_map(|dependency| {
                dependency
                    .components
                    .iter()
                    .map(move |component| (dependency, component))
            })
            .collect(),
        None => {
            eyre::bail!("Provide a dependency target or use --all.");
        }
    };
    let mut selected = Vec::new();
    for (dependency, component) in components {
        if let Some(provider) = preferred_provider(inventory, component, filter) {
            selected.push(SourceAcquisitionTarget {
                dependency,
                component,
                provider: provider.definition(),
            });
        } else if !all {
            eyre::bail!(
                "No configured source provider matching '{}' for {}/{}.",
                filter.label(),
                dependency.id,
                component.id
            );
        }
    }
    if selected.is_empty() {
        eyre::bail!(
            "No declared source providers match '{}' on the selected branch.",
            filter.label()
        );
    }
    Ok(selected)
}

/// Host inputs selected for one dependency source acquisition.
#[derive(Clone, Copy)]
pub struct SourceAcquisitionEnvironment<'a> {
    pub app_home: &'a AppHome,
    pub host: &'a MinecraftToolchainEnvironment,
    pub java_trust: &'a JavaTrustConfig,
    pub java_home: Option<&'a Path>,
}

/// # Errors
/// Returns an error if the selected providers conflict or an acquisition cannot be completed.
pub fn acquire_selected_sources(
    inventory: &DependencyInventory,
    targets: &[SourceAcquisitionTarget<'_>],
    branch: &BranchSelector,
    parallelism: Parallelism,
    cancellation_token: &CancellationToken,
    environment: SourceAcquisitionEnvironment<'_>,
    output: &mut (impl Write + Send),
) -> eyre::Result<()> {
    let platform = targets
        .iter()
        .filter_map(|target| match target.provider {
            SourceProviderV3::PlatformPipeline(provider) => Some(provider),
            _ => None,
        })
        .collect::<Vec<_>>();
    if let Some(first) = platform.first() {
        eyre::ensure!(
            platform
                .iter()
                .all(|provider| provider.derived_checks == first.derived_checks),
            "selected platform providers disagree on source recipe or output"
        );
    }
    coordinate_acquisition(
        targets,
        parallelism,
        cancellation_token,
        |token| {
            acquire_platform_sources(
                inventory,
                branch.clone(),
                platform.first().copied(),
                token,
                environment,
                output,
            )
        },
        |target, token| acquire_independent_source(environment.host, inventory, target, token),
    )
}

fn coordinate_acquisition(
    targets: &[SourceAcquisitionTarget<'_>],
    parallelism: Parallelism,
    cancellation_token: &CancellationToken,
    acquire_platform: impl FnOnce(&CancellationToken) -> eyre::Result<()>,
    acquire_independent: impl Fn(&SourceAcquisitionTarget<'_>, &CancellationToken) -> eyre::Result<()>
    + Sync,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    if targets
        .iter()
        .any(|target| matches!(target.provider, SourceProviderV3::PlatformPipeline(_)))
    {
        // Minecraft and loader providers share one pipeline output and must never build it twice.
        acquire_platform(cancellation_token)?;
    }
    let independent = targets
        .iter()
        .filter(|target| !matches!(target.provider, SourceProviderV3::PlatformPipeline(_)))
        .collect::<Vec<_>>();
    execute_acquisition_tasks(
        &independent,
        parallelism,
        cancellation_token,
        |target, token| acquire_independent(target, token),
    )
}

fn acquire_independent_source(
    host: &MinecraftToolchainEnvironment,
    inventory: &DependencyInventory,
    target: &SourceAcquisitionTarget<'_>,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    cancellation_token.bail_if_cancelled()?;
    match target.provider {
        SourceProviderV3::MavenSources(provider) => {
            acquire_locked_maven_sources(inventory, provider, cancellation_token, &http_fetcher()?)
        }
        SourceProviderV3::Git(provider) => {
            acquire_locked_git_sources(inventory, provider, cancellation_token)
        }
        SourceProviderV3::Decompile(provider) => acquire_locked_decompiled_sources(
            host,
            inventory,
            provider,
            cancellation_token,
            &http_fetcher()?,
        ),
        SourceProviderV3::PlatformPipeline(_) => {
            unreachable!("platform providers are dispatched once")
        }
    }
}

fn execute_acquisition_tasks<T: Sync>(
    tasks: &[T],
    parallelism: Parallelism,
    cancellation_token: &CancellationToken,
    execute: impl Fn(&T, &CancellationToken) -> eyre::Result<()> + Sync,
) -> eyre::Result<()> {
    let Some(limit) = parallelism.limit() else {
        for task in tasks {
            cancellation_token.bail_if_cancelled()?;
            execute(task, cancellation_token)?;
        }
        return Ok(());
    };
    if tasks.is_empty() {
        return Ok(());
    }

    let queue = Arc::new(Mutex::new((0..tasks.len()).collect::<VecDeque<_>>()));
    let stop_starting = Arc::new(AtomicBool::new(false));
    let (sender, receiver) = mpsc::channel::<(usize, eyre::Result<()>)>();
    thread::scope(|scope| {
        let mut workers = Vec::with_capacity(limit.min(tasks.len()));
        for _ in 0..limit.min(tasks.len()) {
            let queue = Arc::clone(&queue);
            let stop_starting = Arc::clone(&stop_starting);
            let sender = sender.clone();
            let cancellation_token = cancellation_token.clone();
            let execute = &execute;
            workers.push(scope.spawn(move || -> eyre::Result<()> {
                loop {
                    if stop_starting.load(Ordering::Acquire) || cancellation_token.is_cancelled() {
                        break;
                    }
                    let task_index = {
                        let mut queue = queue.lock().map_err(|_poisoned| {
                            eyre::eyre!("Source acquisition queue was poisoned")
                        })?;
                        queue.pop_front()
                    };
                    let Some(task_index) = task_index else {
                        break;
                    };
                    let result = execute(&tasks[task_index], &cancellation_token);
                    let failed = result.is_err();
                    if failed {
                        stop_starting.store(true, Ordering::Release);
                    }
                    if sender.send((task_index, result)).is_err() || failed {
                        break;
                    }
                }
                Ok(())
            }));
        }
        drop(sender);
        let mut results = receiver.into_iter().collect::<Vec<_>>();
        for worker in workers {
            worker
                .join()
                .map_err(|_panic| eyre::eyre!("Source acquisition worker panicked"))??;
        }
        results.sort_by_key(|(index, _)| *index);
        for (_, result) in results {
            result?;
        }
        cancellation_token.bail_if_cancelled()
    })
}

fn acquire_catalog_platform_sources(
    inventory: &DependencyInventory,
    provider: &toolchain_lockfile_schema::version::v3::PlatformPipelineSourceProviderV3,
    build: &jar_build::ProjectBuildRequest,
    invocation: &jar_build::InvocationContext,
    cancellation_token: &CancellationToken,
) -> eyre::Result<()> {
    let identity = if let Some(hash) = &provider.derived_checks.source_jar_sha256 {
        hash.clone()
    } else if let Some(hash) = &provider.derived_checks.source_payload_sha256 {
        format!("payload-{hash}")
    } else {
        eyre::bail!("catalog platform source is missing its locked source identity");
    };
    let tree = inventory.local_path(&provider.derived_checks.tree_cache_path)?;
    jar_build::engine::invoke_catalog_platform_source_output(
        build,
        invocation,
        &tree,
        &identity,
        cancellation_token,
    )?;
    eyre::ensure!(
        SourceProviderView::new(
            inventory,
            &SourceProviderV3::PlatformPipeline(provider.clone()),
            0,
        )
        .status()?
            == SourceStatus::Acquired,
        "catalog platform output differs from the exact locked source JAR or filetree"
    );
    Ok(())
}

fn acquire_platform_sources(
    inventory: &DependencyInventory,
    branch: BranchSelector,
    provider: Option<&toolchain_lockfile_schema::version::v3::PlatformPipelineSourceProviderV3>,
    cancellation_token: &CancellationToken,
    environment: SourceAcquisitionEnvironment<'_>,
    output: &mut (impl Write + Send),
) -> eyre::Result<()> {
    let projection = select_platform_source_projection(
        inventory.target.worktree_path.as_path(),
        inventory.target.branch.as_str(),
        provider.and_then(|provider| provider.derived_checks.catalog_projection.as_deref()),
    )?;
    if let Some(provider) =
        provider.filter(|provider| provider.derived_checks.source_payload_sha256.is_some())
    {
        // A tree with the locked payload can serve every projection that selects it.
        if SourceProviderView::new(
            inventory,
            &SourceProviderV3::PlatformPipeline(provider.clone()),
            0,
        )
        .status()?
            == SourceStatus::Acquired
        {
            return Ok(());
        }
    }
    let build = platform_source_build_request(inventory, branch, projection, &environment)?;
    let invocation = jar_build::InvocationContext {
        app_home: environment.app_home.clone(),
        host: environment.host.clone(),
        java_trust: environment.java_trust.clone(),
        cache_home: Some(inventory.cache_home.clone()),
    };
    if let Some(provider) =
        provider.filter(|provider| provider.derived_checks.catalog_projection.is_some())
    {
        acquire_catalog_platform_sources(
            inventory,
            provider,
            &build,
            &invocation,
            cancellation_token,
        )?;
    } else {
        SourceOutputCommand::new(
            SourceOutputOptions {
                project: build,
                layout: SourceOutputLayout::Filetree,
            },
            invocation,
            cancellation_token.clone(),
        )
        .invoke(output)?;
    }
    Ok(())
}

/// Select the build projection for a locked platform source provider.
///
/// # Errors
/// Returns an error when a generated project lacks a compatible catalog provider.
pub fn select_platform_source_projection<'a>(
    repo_root: &Path,
    branch: &'a str,
    locked_projection: Option<&'a str>,
) -> eyre::Result<Option<&'a str>> {
    let Some(selected_key) = branch.strip_prefix("project:") else {
        return Ok(locked_projection);
    };
    let selected_suffix = selected_key.split_once('/').map(|(_, target)| target);
    let Some(locked_key) = locked_projection.filter(|locked_key| {
        *locked_key == selected_key
            || (selected_suffix.is_some()
                && locked_key.split_once('/').map(|(_, target)| target) == selected_suffix)
    }) else {
        eyre::bail!(
            "catalog project `{selected_key}` requires a matching locked catalog platform provider"
        );
    };
    if locked_key != selected_key {
        let catalog = SfmRepoPath::try_from(repo_root)?.read_projections()?;
        let selected_target = catalog.entry(selected_key)?.target_id()?;
        let locked_target = catalog.entry(locked_key)?.target_id()?;
        eyre::ensure!(
            locked_target == selected_target,
            "locked platform projection `{locked_key}` targets Minecraft {locked_target}, but catalog project `{selected_key}` targets {selected_target}"
        );
    }
    Ok(Some(selected_key))
}

fn platform_source_build_request(
    inventory: &DependencyInventory,
    branch: BranchSelector,
    projection: Option<&str>,
    environment: &SourceAcquisitionEnvironment<'_>,
) -> eyre::Result<jar_build::ProjectBuildRequest> {
    let (selection, cache_root, java_home) = if let Some(projection) = projection {
        (
            jar_build::BuildSelection::Projection {
                repo_root: SfmRepoPath::try_from(inventory.target.worktree_path.as_path())?,
                projections: vec![ProjectionName::parse(projection)?],
            },
            Some(inventory.cache_home.0.clone()),
            environment.java_home.map(Path::to_path_buf),
        )
    } else {
        (
            jar_build::BuildSelection::Worktree(branch.into_query(environment.app_home)?),
            None,
            None,
        )
    };
    Ok(jar_build::ProjectBuildRequest {
        targets: jar_build::ProjectTargets {
            selection,
            skip_source_checks: false,
            batch: jar_build::TargetBatchOptions::default(),
            plan_json: None,
        },
        build: jar_build::ProjectBuildOptions {
            cache: jar_build::BuildCacheOptions {
                root: cache_root,
                refresh: false,
            },
            java_home,
            ..Default::default()
        },
    })
}

#[must_use]
pub(crate) fn provider_matches(
    provider: &SourceProviderV3,
    selector: DependencySourceProviderSelector,
) -> bool {
    matches!(selector, DependencySourceProviderSelector::Any)
        || matches!(
            (provider, selector),
            (
                SourceProviderV3::MavenSources(_),
                DependencySourceProviderSelector::MavenSources
            )
        )
        || matches!(
            (provider, selector),
            (
                SourceProviderV3::Git(_),
                DependencySourceProviderSelector::Git
            )
        )
        || matches!(
            (provider, selector),
            (
                SourceProviderV3::Decompile(_),
                DependencySourceProviderSelector::Decompile
            )
        )
        || matches!(
            (provider, selector),
            (
                SourceProviderV3::PlatformPipeline(_),
                DependencySourceProviderSelector::PlatformPipeline
            )
        )
}

#[must_use]
pub(crate) fn provider_id(provider: &SourceProviderV3) -> &str {
    match provider {
        SourceProviderV3::MavenSources(provider) => &provider.id,
        SourceProviderV3::Git(provider) => &provider.id,
        SourceProviderV3::Decompile(provider) => &provider.id,
        SourceProviderV3::PlatformPipeline(provider) => &provider.id,
    }
}

fn select_component<'a>(
    inventory: &'a DependencyInventory,
    target: &str,
) -> eyre::Result<(&'a DependencyV3, &'a DependencyComponentV3)> {
    let mut parts = target.split('/');
    let dependency_id = parts.next().unwrap_or_default();
    let component_id = parts.next();
    if dependency_id.is_empty() || parts.next().is_some() {
        eyre::bail!("Expected dependency or dependency/component, got '{target}'.");
    }
    let dependency = inventory.dependency(dependency_id)?;
    let component = match component_id {
        Some(component_id) => dependency
            .components
            .iter()
            .find(|component| component.id == component_id)
            .ok_or_else(|| eyre::eyre!("Unknown component '{target}'."))?,
        None if dependency.components.len() == 1 => &dependency.components[0],
        None => {
            eyre::bail!(
                "Dependency '{dependency_id}' has multiple components; select dependency/component explicitly."
            );
        }
    };
    Ok((dependency, component))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::branch_targets::BranchName;
    use crate::branch_targets::WorktreePath;
    use crate::branch_targets::WorktreeTarget;
    use crate::paths::CacheHome;
    use crate::source_projection::core_catalog::fixture_catalog_json;
    use crate::source_projection::projection_definitions::CATALOG_PATH;
    use crate::toolchain_lockfile_schema::read_current;
    use crate::toolchain_lockfile_schema::version::v3::GitSourceDeclarationV3;
    use crate::toolchain_lockfile_schema::version::v3::GitSourceDerivedChecksV3;
    use crate::toolchain_lockfile_schema::version::v3::GitSourceProviderV3;
    use crate::toolchain_lockfile_schema::version::v3::MavenSourceDeclarationV3;
    use crate::toolchain_lockfile_schema::version::v3::MavenSourceDerivedChecksV3;
    use crate::toolchain_lockfile_schema::version::v3::MavenSourceProviderV3;
    use gix::objs::Tree;
    use gix::objs::tree::Entry as TreeEntry;
    use sfm_core::hash::ContentHash;
    use sfm_core::hash::ContentHashAlgorithm;
    use std::fs;
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    #[test]
    fn preflight_covers_acquired_missing_stale_and_partial_component_statuses() {
        let acquired_cache = tempfile::tempdir().expect("acquired cache");
        let mut acquired = fixture(CacheHome(acquired_cache.path().to_path_buf()));
        set_git_providers(&mut acquired, &["first"]);
        materialize_git_provider(&mut acquired, "first");
        let acquired_preflight = cc_preflight(&acquired);
        assert_eq!(
            acquired_preflight.components[0].status,
            SourceStatus::Acquired
        );
        assert_eq!(acquired_preflight.roots.len(), 1);
        assert_eq!(acquired_preflight.missing.len(), 0);

        let missing_cache = tempfile::tempdir().expect("missing cache");
        let mut missing = fixture(CacheHome(missing_cache.path().to_path_buf()));
        set_git_providers(&mut missing, &["first"]);
        let missing_preflight = cc_preflight(&missing);
        assert_eq!(
            missing_preflight.components[0].status,
            SourceStatus::Missing
        );
        assert_eq!(missing_preflight.roots.len(), 0);
        assert_eq!(missing_preflight.missing[0].reason, "missing");

        let stale_cache = tempfile::tempdir().expect("stale cache");
        let mut stale = fixture(CacheHome(stale_cache.path().to_path_buf()));
        set_stale_maven_provider(&mut stale);
        let stale_preflight = cc_preflight(&stale);
        assert_eq!(stale_preflight.components[0].status, SourceStatus::Stale);
        assert_eq!(stale_preflight.missing[0].reason, "stale");

        let partial_cache = tempfile::tempdir().expect("partial cache");
        let mut partial = fixture(CacheHome(partial_cache.path().to_path_buf()));
        set_git_providers(&mut partial, &["first", "second"]);
        materialize_git_provider(&mut partial, "first");
        let partial_preflight = cc_preflight(&partial);
        assert_eq!(
            partial_preflight.components[0].status,
            SourceStatus::Partial
        );
        assert_eq!(partial_preflight.roots.len(), 1);
        assert_eq!(partial_preflight.missing.len(), 1);
    }

    #[test]
    fn preferred_provider_follows_declaration_priority_even_when_later_provider_is_acquired() {
        let cache = tempfile::tempdir().expect("temporary cache");
        let mut inventory = fixture(CacheHome(cache.path().to_path_buf()));
        set_git_providers(&mut inventory, &["first", "second"]);
        materialize_git_provider(&mut inventory, "second");
        let filter = SourceProviderFilter::default();
        let component = cc_component(&inventory);

        let preferred = preferred_provider(&inventory, component, &filter)
            .expect("preferred provider should exist");
        assert_eq!(preferred.id(), "first");
        assert_eq!(preferred.priority(), 0);
        assert_eq!(
            preferred.status().expect("provider status"),
            SourceStatus::Missing
        );

        let preflight = preflight_sources(
            &inventory,
            &["cc-tweaked".to_owned()],
            &filter,
            SourceProviderSelection::PreferredMatching,
        )
        .expect("preferred preflight");
        assert_eq!(preflight.components[0].providers.len(), 1);
        assert_eq!(preflight.components[0].providers[0].id, "first");
        assert_eq!(
            preflight.components[0]
                .preferred_provider
                .as_ref()
                .unwrap()
                .id,
            "first"
        );
    }

    #[test]
    fn all_acquisition_uses_first_matching_provider_per_component() {
        let inventory = fixture(CacheHome(PathBuf::from("cache")));
        let selected =
            acquisition_targets(&inventory, None, true, &SourceProviderFilter::default())
                .expect("all source acquisition should select configured providers");
        let identities = selected
            .iter()
            .map(|target| format!("{}:{}", target.identity(), target.provider_id()))
            .collect::<Vec<_>>();

        assert!(identities.contains(&"cc-tweaked/main:git".to_owned()));
        assert!(identities.contains(&"mekanism/main:git".to_owned()));
        assert!(identities.contains(&"minecraft/main:minecraft-pipeline".to_owned()));
        assert!(identities.contains(&"forge/userdev:loader-pipeline".to_owned()));
        assert!(
            !identities
                .iter()
                .any(|identity| identity.contains("cloth-config"))
        );
    }

    #[test]
    fn shared_platform_pipeline_is_dispatched_exactly_once() {
        let inventory = fixture(CacheHome(PathBuf::from("cache")));
        let targets = acquisition_targets(
            &inventory,
            None,
            true,
            &SourceProviderFilter {
                provider: Some(DependencySourceProviderSelector::PlatformPipeline),
                provider_id: None,
            },
        )
        .expect("platform targets");
        assert!(
            targets.len() >= 2,
            "fixture should share the platform pipeline"
        );
        let platform_calls = AtomicUsize::new(0);
        let independent_calls = AtomicUsize::new(0);

        coordinate_acquisition(
            &targets,
            Parallelism::Sequential,
            &CancellationToken::new(),
            |_token| {
                platform_calls.fetch_add(1, Ordering::SeqCst);
                Ok(())
            },
            |_target, _token| {
                independent_calls.fetch_add(1, Ordering::SeqCst);
                Ok(())
            },
        )
        .expect("coordinated acquisition");

        assert_eq!(platform_calls.load(Ordering::SeqCst), 1);
        assert_eq!(independent_calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn catalog_platform_build_uses_selected_projection_and_optional_java_home() {
        let repo = tempfile::tempdir().expect("source repository");
        write_platform_source_catalog(repo.path());
        let cache = repo.path().join("cache");
        let mut inventory = fixture(CacheHome(cache.clone()));
        inventory.target.worktree_path = WorktreePath::from(repo.path().to_path_buf());
        inventory.target.branch = BranchName::from("project:sfm-4.35.0/mc-1.21.1");
        let environment = SourceAcquisitionEnvironment {
            app_home: &AppHome(repo.path().join("app")),
            host: &MinecraftToolchainEnvironment::default(),
            java_trust: &JavaTrustConfig::default(),
            java_home: None,
        };
        let java_override = repo.path().join("jdk");

        let projection = select_platform_source_projection(
            repo.path(),
            inventory.target.branch.as_str(),
            Some("sfm-dev/mc-1.21.1"),
        )
        .expect("the locked provider covers this catalog target");
        for java_home in [None, Some(java_override.as_path())] {
            let build = platform_source_build_request(
                &inventory,
                BranchSelector("project:sfm-4.35.0/mc-1.21.1".to_owned()),
                projection,
                &SourceAcquisitionEnvironment {
                    java_home,
                    ..environment
                },
            )
            .expect("catalog platform build options");
            let jar_build::BuildSelection::Projection { projections, .. } = build.targets.selection
            else {
                panic!("expected a catalog projection");
            };
            assert_eq!(projections.len(), 1);
            assert_eq!(projections[0].as_str(), "sfm-4.35.0/mc-1.21.1");
            assert_eq!(build.build.cache.root.as_deref(), Some(cache.as_path()));
            assert_eq!(build.build.java_home.as_deref(), java_home);
        }
    }

    #[test]
    fn named_platform_sources_require_an_exact_locked_catalog_target_suffix() {
        let repo = tempfile::tempdir().expect("source repository");
        let selected_key = "sfm-4.35.0/mc-1.21.1";
        let branch = "project:sfm-4.35.0/mc-1.21.1";
        assert_eq!(
            select_platform_source_projection(repo.path(), branch, Some(selected_key)).unwrap(),
            Some(selected_key)
        );
        for locked_projection in [
            None,
            Some("mc-1.21.1"),
            Some("sfm-dev/mc-1.21.10"),
            Some("sfm-dev/custom/mc-1.21.1"),
        ] {
            let error = select_platform_source_projection(repo.path(), branch, locked_projection)
                .expect_err("the locked provider must match the exact catalog target suffix");
            assert!(
                error
                    .to_string()
                    .contains("requires a matching locked catalog platform provider")
            );
        }
    }

    #[test]
    fn matching_suffixes_must_resolve_to_the_same_catalog_minecraft_target() {
        let repo = tempfile::tempdir().expect("source repository");
        write_platform_source_catalog(repo.path());
        let branch = "project:sfm-4.35.0/mc-1.21.1";

        let different_target =
            select_platform_source_projection(repo.path(), branch, Some("sfm-other/mc-1.21.1"))
                .expect_err("the catalog assigns this projection to a different Minecraft target");
        assert!(different_target.to_string().contains("targets Minecraft"));

        let absent =
            select_platform_source_projection(repo.path(), branch, Some("sfm-unknown/mc-1.21.1"))
                .expect_err("the exact locked key must exist in the catalog");
        assert!(absent.to_string().contains("unknown projection key"));
    }

    #[test]
    fn selection_requires_exactly_one_target_mode() {
        let inventory = fixture(CacheHome(PathBuf::from("cache")));
        let filter = SourceProviderFilter::default();
        let neither = acquisition_targets(&inventory, None, false, &filter)
            .expect_err("omitting target mode should fail");
        assert!(neither.to_string().contains("target or use --all"));
        let both = acquisition_targets(&inventory, Some("cc-tweaked"), true, &filter)
            .expect_err("combining target and --all should fail");
        assert!(
            both.to_string()
                .contains("either a dependency target or --all")
        );
    }

    #[test]
    fn bounded_parallel_dispatch_runs_independent_tasks_concurrently() {
        let tasks = [0, 1, 2, 3];
        let active = AtomicUsize::new(0);
        let maximum_active = AtomicUsize::new(0);
        let completed = AtomicUsize::new(0);
        execute_acquisition_tasks(
            &tasks,
            Parallelism::Parallel { limit: 2 },
            &CancellationToken::new(),
            |_task, _token| {
                let current = active.fetch_add(1, Ordering::SeqCst) + 1;
                maximum_active.fetch_max(current, Ordering::SeqCst);
                thread::sleep(Duration::from_millis(25));
                active.fetch_sub(1, Ordering::SeqCst);
                completed.fetch_add(1, Ordering::SeqCst);
                Ok(())
            },
        )
        .expect("parallel task dispatch should complete");

        assert_eq!(completed.load(Ordering::SeqCst), tasks.len());
        assert_eq!(maximum_active.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn bounded_parallel_dispatch_stops_starting_after_failure() {
        let tasks = [0, 1, 2];
        let seen = Mutex::new(Vec::new());
        let error = execute_acquisition_tasks(
            &tasks,
            Parallelism::Parallel { limit: 1 },
            &CancellationToken::new(),
            |task, _token| {
                seen.lock()
                    .expect("task list should not be poisoned")
                    .push(*task);
                if *task == 1 {
                    eyre::bail!("expected source acquisition failure");
                }
                Ok(())
            },
        )
        .expect_err("failing source acquisition should stop new work");

        assert!(
            error
                .to_string()
                .contains("expected source acquisition failure")
        );
        assert_eq!(
            *seen.lock().expect("task list should not be poisoned"),
            [0, 1]
        );
    }

    fn cc_preflight(inventory: &DependencyInventory) -> SourcePreflight {
        preflight_sources(
            inventory,
            &["cc-tweaked".to_owned()],
            &SourceProviderFilter::default(),
            SourceProviderSelection::AllMatching,
        )
        .expect("source preflight")
    }

    fn cc_component(inventory: &DependencyInventory) -> &DependencyComponentV3 {
        &inventory
            .dependency("cc-tweaked")
            .expect("CC:Tweaked fixture")
            .components[0]
    }

    fn cc_component_mut(inventory: &mut DependencyInventory) -> &mut DependencyComponentV3 {
        &mut inventory
            .lockfile
            .dependencies
            .iter_mut()
            .find(|dependency| dependency.id == "cc-tweaked")
            .expect("CC:Tweaked fixture")
            .components[0]
    }

    fn set_git_providers(inventory: &mut DependencyInventory, ids: &[&str]) {
        cc_component_mut(inventory).source_providers = ids
            .iter()
            .map(|id| {
                SourceProviderV3::Git(GitSourceProviderV3 {
                    id: (*id).to_owned(),
                    declaration: GitSourceDeclarationV3 {
                        remote_url: format!("https://example.invalid/{id}.git"),
                        requested_revision: "v1".to_owned(),
                        roots: vec!["src/main/java".to_owned()],
                    },
                    derived_checks: GitSourceDerivedChecksV3 {
                        commit: "0123456789abcdef".to_owned(),
                        repository_cache_path: PathBuf::from(format!(
                            "$sfm-cache/sources/git/repositories/{id}.git"
                        )),
                        tree_cache_path: PathBuf::from(format!(
                            "$sfm-cache/sources/git/trees/{id}/revision"
                        )),
                    },
                })
            })
            .collect();
    }

    fn materialize_git_provider(inventory: &mut DependencyInventory, id: &str) {
        use gix::objs::tree::EntryKind;

        let provider = cc_component(inventory)
            .source_providers
            .iter()
            .find(|provider| provider_id(provider) == id)
            .expect("Git provider")
            .clone();
        let SourceProviderV3::Git(provider) = provider else {
            panic!("expected Git provider");
        };
        let repository_path = inventory
            .local_path(&provider.derived_checks.repository_cache_path)
            .expect("checked fixture inventory");
        let tree_path = inventory
            .local_path(&provider.derived_checks.tree_cache_path)
            .expect("checked fixture inventory");
        fs::create_dir_all(repository_path.parent().expect("repository parent"))
            .expect("repository cache parent");
        let repository = gix::init_bare(&repository_path).expect("synthetic Git repository");
        let source = b"package example; class Example {}\n";
        let blob = repository.write_blob(source).expect("source blob").detach();
        let mut tree = repository
            .write_object(Tree {
                entries: vec![TreeEntry {
                    mode: EntryKind::Blob.into(),
                    filename: "Example.java".into(),
                    oid: blob,
                }],
            })
            .expect("source tree")
            .detach();
        for segment in ["java", "main", "src"] {
            tree = repository
                .write_object(Tree {
                    entries: vec![TreeEntry {
                        mode: EntryKind::Tree.into(),
                        filename: segment.into(),
                        oid: tree,
                    }],
                })
                .expect("parent tree")
                .detach();
        }
        let commit_bytes = format!(
            "tree {tree}\nauthor Test <test@example.invalid> 1 +0000\ncommitter Test <test@example.invalid> 1 +0000\n\nsource\n"
        );
        let commit = repository
            .write_object(
                gix::objs::CommitRef::from_bytes(commit_bytes.as_bytes(), repository.object_hash())
                    .expect("synthetic commit"),
            )
            .expect("commit object")
            .detach()
            .to_string();
        let SourceProviderV3::Git(selected) = cc_component_mut(inventory)
            .source_providers
            .iter_mut()
            .find(|candidate| provider_id(candidate) == id)
            .expect("selected Git provider")
        else {
            panic!("expected Git provider");
        };
        selected.derived_checks.commit = commit.clone();
        let source_root = tree_path.join("src/main/java");
        fs::create_dir_all(&source_root).expect("source root");
        fs::write(source_root.join("Example.java"), source).expect("source file");
        fs::write(tree_path.join(".sfm-git-commit"), commit).expect("completion marker");
    }

    fn set_stale_maven_provider(inventory: &mut DependencyInventory) {
        let expected = ContentHash::from_bytes(b"expected", ContentHashAlgorithm::Blake3);
        cc_component_mut(inventory).source_providers =
            vec![SourceProviderV3::MavenSources(MavenSourceProviderV3 {
                id: "maven-sources".to_owned(),
                declaration: MavenSourceDeclarationV3 {
                    requested_coordinate: "example:test:1:sources".to_owned(),
                    repository_id: "fixture".to_owned(),
                    roots: vec!["src".to_owned()],
                },
                derived_checks: MavenSourceDerivedChecksV3 {
                    resolved_coordinate: "example:test:1:sources".to_owned(),
                    url: "https://example.invalid/test-sources.jar".to_owned(),
                    hash: expected,
                    archive_cache_path: PathBuf::from("$sfm-cache/sources/maven/test-sources.jar"),
                    tree_cache_path: PathBuf::from("$sfm-cache/sources/maven/test/tree"),
                },
            })];
        let SourceProviderV3::MavenSources(provider) = &cc_component(inventory).source_providers[0]
        else {
            unreachable!()
        };
        let archive = inventory
            .local_path(&provider.derived_checks.archive_cache_path)
            .expect("checked fixture inventory");
        fs::create_dir_all(archive.parent().expect("archive parent")).expect("archive parent");
        fs::write(archive, b"stale").expect("stale archive");
    }

    fn write_platform_source_catalog(repo: &Path) {
        let catalog = repo.join(CATALOG_PATH);
        fs::create_dir_all(catalog.parent().expect("catalog parent")).expect("catalog directory");
        fs::write(
            catalog,
            fixture_catalog_json(
                r#"{
                    "sfm-dev/mc-1.21.1": {"minecraft_version":"1.21.1","mod_version":"4.34.0","environment":"dev","features":[]},
                    "sfm-4.35.0/mc-1.21.1": {"minecraft_version":"1.21.1","mod_version":"4.35.0","environment":"release","features":[]},
                    "sfm-other/mc-1.21.1": {"minecraft_version":"1.21","mod_version":"4.34.0","environment":"dev","features":[]}
                }"#,
                "{}",
            ),
        )
        .expect("platform source catalog");
    }

    fn fixture(cache_home: CacheHome) -> DependencyInventory {
        let input = include_str!("../../../tests/fixtures/sample-v4-sfm-toolchain.lock.json");
        DependencyInventory {
            target: WorktreeTarget {
                branch: BranchName::from("1.19.2"),
                worktree_path: WorktreePath::from(PathBuf::from("fixture")),
                core: true,
                mc_version: None,
            },
            lockfile_path: PathBuf::from("fixture/sfm-toolchain.lock.json"),
            cache_home,
            original_input: input.to_owned(),
            lockfile: read_current(input).expect("v3 fixture"),
        }
    }
}
