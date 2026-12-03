use super::ReviewSessionGitPathWitnessOutput;
use facet::Facet;

#[derive(Debug, Facet)]
pub struct ReviewSessionWorkingTreeChangeOutput {
    pub index_status: String,
    pub worktree_status: String,
    pub path: ReviewSessionGitPathWitnessOutput,
    #[facet(skip_serializing_if = Option::is_none)]
    pub previous_path: Option<ReviewSessionGitPathWitnessOutput>,
    pub review_evidence_only: bool,
}
