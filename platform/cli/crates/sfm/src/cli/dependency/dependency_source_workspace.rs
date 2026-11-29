use super::dependency_context::load_inventory;
use crate::cli::jar::BranchSelector;
use crate::dependency_inventory::DependencyInventory;
use crate::paths::AppHome;
use crate::paths::CacheHome;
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
            Self::Branch(branch) => load_inventory((*branch).clone(), cache_home, app_home),
            Self::Project(project_root) => {
                DependencyInventory::load_project(project_root, cache_home.clone())
            }
        }
    }
}
