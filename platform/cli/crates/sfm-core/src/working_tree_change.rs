use crate::ambient_git_path_witness::AmbientGitPathWitness;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkingTreeChange {
    pub index_status: char,
    pub worktree_status: char,
    pub path: AmbientGitPathWitness,
    pub previous_path: Option<AmbientGitPathWitness>,
    pub review_evidence_only: bool,
}
