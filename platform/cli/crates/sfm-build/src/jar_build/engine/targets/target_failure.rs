use crate::branch_targets::BranchName;
use crate::branch_targets::WorktreeTarget;
use std::path::PathBuf;

#[derive(Debug)]
pub(in crate::jar_build::engine) struct TargetFailure {
    pub(in crate::jar_build::engine) branch: BranchName,
    pub(in crate::jar_build::engine) worktree_path: PathBuf,
    pub(in crate::jar_build::engine) error: String,
}

impl TargetFailure {
    pub(in crate::jar_build::engine) fn new(target: &WorktreeTarget, error: &eyre::Report) -> Self {
        Self::from_message(target, format!("{error:?}"))
    }

    pub(in crate::jar_build::engine) fn from_message(
        target: &WorktreeTarget,
        error: impl Into<String>,
    ) -> Self {
        Self {
            branch: target.branch.clone(),
            worktree_path: target.worktree_path.as_path().to_path_buf(),
            error: error.into(),
        }
    }
}
