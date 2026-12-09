use sfm_build::branch_selector::BranchSelector;
use sfm_build::dependency_inventory::DependencyInventory;
use sfm_core::paths::AppHome;
use sfm_core::paths::CacheHome;
use std::path::PathBuf;

pub(super) enum DependencySourceWorkspace<'a> {
    Branch(&'a BranchSelector),
    Project(PathBuf),
}

impl DependencySourceWorkspace<'_> {
    pub(super) fn load_inventory(
        &self,
        cache_home: &CacheHome,
        app_home: &AppHome,
    ) -> eyre::Result<DependencyInventory> {
        match self {
            Self::Branch(branch) => {
                let query = (*branch).clone().into_query(app_home)?;
                DependencyInventory::load(&query, cache_home.clone(), app_home)
            }
            Self::Project(project_root) => {
                DependencyInventory::load_project(project_root, cache_home.clone())
            }
        }
    }
}
