use crate::branch_targets::BranchName;
use crate::source_projection;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub(in crate::jar_build::engine) enum BuildProjectIdentity {
    Worktree {
        branch: BranchName,
        root: PathBuf,
    },
    Catalog {
        project: Arc<source_projection::catalog_owned_project::CatalogOwnedProject>,
        target: Arc<source_projection::native_project_target::NativeProjectTarget>,
    },
}

impl BuildProjectIdentity {
    pub(in crate::jar_build::engine) fn catalog_project(
        &self,
    ) -> Option<&source_projection::catalog_owned_project::CatalogOwnedProject> {
        match self {
            Self::Worktree { .. } => None,
            Self::Catalog { project, .. } => Some(project),
        }
    }

    pub(in crate::jar_build::engine) fn catalog_target(
        &self,
    ) -> Option<&source_projection::native_project_target::NativeProjectTarget> {
        match self {
            Self::Worktree { .. } => None,
            Self::Catalog { target, .. } => Some(target),
        }
    }

    pub(in crate::jar_build::engine) fn catalog_owner(
        &self,
    ) -> Option<(
        &source_projection::catalog_owned_project::CatalogOwnedProject,
        &source_projection::native_project_target::NativeProjectTarget,
    )> {
        match self {
            Self::Worktree { .. } => None,
            Self::Catalog { project, target } => Some((project, target)),
        }
    }

    pub(in crate::jar_build::engine) fn is_catalog_release(&self) -> bool {
        self.catalog_project().is_some_and(|project| {
            project.receipt().environment
                == source_projection::projection_environment::ProjectionEnvironment::Release
        })
    }

    pub(in crate::jar_build::engine) fn legacy_branch(&self) -> Option<&BranchName> {
        match self {
            Self::Worktree { branch, .. } => Some(branch),
            Self::Catalog { .. } => None,
        }
    }

    pub(in crate::jar_build::engine) fn repository_root(&self) -> &Path {
        match self {
            Self::Worktree { root, .. } => root,
            Self::Catalog { project, .. } => project.repo_root(),
        }
    }

    pub(in crate::jar_build::engine) fn minecraft_dir(&self) -> PathBuf {
        match self {
            Self::Worktree { root, .. } => root.join("platform/minecraft"),
            Self::Catalog { project, .. } => {
                // Ownership keeps its canonical path in the checked handle.
                // Java NIO tools reject Windows verbatim prefixes in arguments;
                // simplify only when dunce proves equivalent Win32 spelling.
                dunce::simplified(project.project_root()).to_path_buf()
            }
        }
    }

    pub(in crate::jar_build::engine) fn recheck(&self) -> eyre::Result<()> {
        if let Self::Catalog { project, target } = self {
            target.recheck_with_project(project)?;
        }
        Ok(())
    }

    pub(in crate::jar_build::engine) fn is_catalog_owned(&self) -> bool {
        matches!(self, Self::Catalog { .. })
    }
}
