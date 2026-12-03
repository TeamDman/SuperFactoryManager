use crate::branch_selector::BranchSelector;
use crate::branch_targets;
use crate::cancellation::CancellationToken;
use crate::jar_build::engine::native_cache_root;
use crate::jar_build::engine::select_source_cache_with_home;
use crate::paths::AppHome;
use crate::paths::CacheHome;
use crate::source_projection;
use std::path::Path;
use std::sync::Arc;

pub struct SelectedSourceCache {
    pub(in crate::jar_build::engine) home: CacheHome,
    pub(in crate::jar_build::engine) _owner: Arc<native_cache_root::NativeCacheRoot>,
}

impl SelectedSourceCache {
    #[must_use]
    pub fn home(&self) -> &CacheHome {
        &self.home
    }
}

/// # Errors
/// Returns an error if the repository or native source cache cannot be opened.
pub fn select_source_cache(
    repository: &Path,
    explicit: Option<&Path>,
    cancellation: &CancellationToken,
) -> eyre::Result<SelectedSourceCache> {
    select_source_cache_with_home(repository, explicit, None, cancellation)
}

/// # Errors
/// Returns an error if the branch does not select one worktree or its source cache cannot be opened.
pub fn select_branch_source_cache_with_home(
    branch: &BranchSelector,
    explicit: Option<&Path>,
    cache_home: Option<&CacheHome>,
    cancellation: &CancellationToken,
    app_home: &AppHome,
) -> eyre::Result<SelectedSourceCache> {
    let target = branch_targets::select_single_worktree_target(
        &branch.clone().into_query(app_home)?,
        app_home,
    )?;
    select_source_cache_with_home(
        target.worktree_path.as_path(),
        explicit,
        cache_home,
        cancellation,
    )
}

/// # Errors
/// Returns an error if the project cannot be resolved in its catalog or the cache cannot be opened.
pub fn select_project_source_cache_with_home(
    project_root: &Path,
    explicit: Option<&Path>,
    cache_home: Option<&CacheHome>,
    cancellation: &CancellationToken,
) -> eyre::Result<SelectedSourceCache> {
    let (catalog, _) = source_projection::core_catalog::CoreCatalog::for_project(project_root)?;
    select_source_cache_with_home(&catalog.repo_root, explicit, cache_home, cancellation)
}

/// # Errors
/// Returns an error if the project cannot be resolved in its catalog or the cache cannot be opened.
pub fn select_project_source_cache(
    project_root: &Path,
    explicit: Option<&Path>,
    cancellation: &CancellationToken,
) -> eyre::Result<SelectedSourceCache> {
    select_project_source_cache_with_home(project_root, explicit, None, cancellation)
}
