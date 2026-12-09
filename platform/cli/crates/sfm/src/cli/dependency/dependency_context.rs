use crate::cli::projection_selector::resolve_projection_root;
use crate::cli::workspace_target_selection::WorkspaceTargetSelection;
use sfm_build::dependency_inventory::DependencyInventory;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use std::path::Path;

pub(super) fn load_inventory(
    selection: WorkspaceTargetSelection,
    invocation_dir: &Path,
    cache_home: &CacheHome,
    app_home: &AppHome,
) -> eyre::Result<DependencyInventory> {
    match selection {
        WorkspaceTargetSelection::Branch(branch) => {
            let query = branch.into_query(app_home)?;
            DependencyInventory::load(&query, cache_home.clone(), app_home)
        }
        WorkspaceTargetSelection::Projection {
            selector,
            repo_root,
        } => {
            let project_root =
                resolve_projection_root(&selector, repo_root.as_deref(), invocation_dir, app_home)?;
            DependencyInventory::load_project(&project_root, cache_home.clone())
        }
    }
}
