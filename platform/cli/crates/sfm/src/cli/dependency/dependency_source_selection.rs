use super::DependencySourceSelectionArgs;
use super::dependency_source_workspace::DependencySourceWorkspace;
use crate::cli::projection_selector::resolve_projection_root;
use sfm_build::branch_selector::BranchSelector;
use sfm_core::paths::AppHome;
use std::path::Path;
use std::path::PathBuf;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum DependencySourceSelection {
    Branch(BranchSelector),
    ProjectRoot(PathBuf),
    Projection {
        key: String,
        repo_root: Option<PathBuf>,
    },
}

impl DependencySourceSelection {
    pub(super) fn workspace(
        &self,
        invocation_dir: &Path,
        app_home: &AppHome,
    ) -> eyre::Result<DependencySourceWorkspace<'_>> {
        match self {
            Self::Branch(branch) => Ok(DependencySourceWorkspace::Branch(branch)),
            Self::ProjectRoot(root) => Ok(DependencySourceWorkspace::Project(
                invocation_dir.join(root),
            )),
            Self::Projection { key, repo_root } => Ok(DependencySourceWorkspace::Project(
                resolve_projection_root(key, repo_root.as_deref(), invocation_dir, app_home)?,
            )),
        }
    }

    pub(crate) fn to_args(&self) -> DependencySourceSelectionArgs {
        match self {
            Self::Branch(branch) => DependencySourceSelectionArgs {
                branch: Some(branch.clone()),
                ..DependencySourceSelectionArgs::default()
            },
            Self::ProjectRoot(root) => DependencySourceSelectionArgs {
                project_root: Some(root.clone()),
                ..DependencySourceSelectionArgs::default()
            },
            Self::Projection { key, repo_root } => DependencySourceSelectionArgs {
                projection: Some(key.clone()),
                repo_root: repo_root.clone(),
                ..DependencySourceSelectionArgs::default()
            },
        }
    }
}

impl From<BranchSelector> for DependencySourceSelection {
    fn from(branch: BranchSelector) -> Self {
        Self::Branch(branch)
    }
}
