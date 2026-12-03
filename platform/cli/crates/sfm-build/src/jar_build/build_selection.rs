use crate::branch_targets::BranchQuery;
use crate::source_projection::ProjectionName;
use crate::source_projection::sfm_repo_path::SfmRepoPath;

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
    pub(crate) fn worktree_query(&self) -> eyre::Result<&BranchQuery> {
        match self {
            Self::Worktree(query) => Ok(query),
            Self::Projection { .. } => {
                eyre::bail!("projection cannot be resolved as a Git branch");
            }
        }
    }
}
