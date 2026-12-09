use crate::branch_targets::BranchName;
use crate::branch_targets::BranchQuery;
use crate::branch_targets::MinecraftVersion;
use crate::branch_targets::WorktreePath;
use crate::branch_targets::WorktreeTarget;
use crate::branch_targets::select_required_worktree_targets;
use crate::paths::AppHome;
use crate::source_projection::ProjectionName;
use crate::source_projection::checked_path::checked_directory;
use crate::source_projection::sfm_repo_path::SfmRepoPath;
use eyre::WrapErr as _;

/// Build identity is separate from Git operations. Worktrees remain an internal
/// adapter for existing callers; the shared CLI accepts projections only.
#[derive(Clone, Debug)]
pub enum BuildSelection {
    Worktree(BranchQuery),
    Projection {
        repo_root: SfmRepoPath,
        projections: Vec<ProjectionName>,
    },
}

impl BuildSelection {
    pub(crate) const fn is_projection(&self) -> bool {
        matches!(self, Self::Projection { .. })
    }

    pub(crate) fn display_label(&self) -> String {
        match self {
            Self::Worktree(query) => query.to_string(),
            Self::Projection { projections, .. } => projections
                .iter()
                .map(ProjectionName::as_str)
                .collect::<Vec<_>>()
                .join(","),
        }
    }

    pub(crate) fn worktree_query(&self) -> eyre::Result<&BranchQuery> {
        match self {
            Self::Worktree(query) => Ok(query),
            Self::Projection { .. } => {
                eyre::bail!("projection cannot be resolved as a Git branch");
            }
        }
    }

    pub(crate) fn resolve_project_targets(
        &self,
        app_home: &AppHome,
    ) -> eyre::Result<Vec<WorktreeTarget>> {
        match self {
            Self::Worktree(query) => select_required_worktree_targets(query, app_home),
            Self::Projection {
                repo_root,
                projections,
            } => {
                eyre::ensure!(
                    !projections.is_empty(),
                    "Projection selection did not match any projections."
                );
                let catalog = repo_root.read_projections()?;
                let mut targets = Vec::with_capacity(projections.len());
                for projection in projections {
                    let key = projection.as_str();
                    let definition = catalog.entry(key)?;
                    let relative_dir = catalog.project_dir(key)?;
                    let project_root = checked_directory(&repo_root.as_path().join(relative_dir))
                        .wrap_err_with(|| {
                        format!("cannot resolve project root for projection `{key}`")
                    })?;
                    let mc_version = Some(MinecraftVersion::parse(&definition.minecraft_version)?);
                    targets.push(WorktreeTarget {
                        branch: BranchName::from(key.to_owned()),
                        worktree_path: WorktreePath::from(project_root),
                        core: false,
                        mc_version,
                    });
                }
                Ok(targets)
            }
        }
    }
}
