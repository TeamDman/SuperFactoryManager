use super::ReviewSessionRepositoryDiagnosticOutput;
use super::ReviewSessionWorkingTreeChangeOutput;
use facet::Facet;
use sfm_release_review::release_review_git;

#[derive(Debug, Facet)]
pub struct ReviewSessionWorkingTreeOutput {
    pub schema: String,
    pub checked_at_unix_millis: u64,
    #[facet(skip_serializing_if = Option::is_none)]
    pub head: Option<String>,
    // None is unavailable, never equivalent to a clean working tree.
    #[facet(skip_serializing_if = Option::is_none)]
    pub source_dirty: Option<bool>,
    pub changes: Vec<ReviewSessionWorkingTreeChangeOutput>,
    pub diagnostics: Vec<ReviewSessionRepositoryDiagnosticOutput>,
}

pub(super) fn working_tree_output(
    evidence: release_review_git::WorkingTreeEvidence,
) -> ReviewSessionWorkingTreeOutput {
    ReviewSessionWorkingTreeOutput {
        schema: evidence.schema.to_owned(),
        checked_at_unix_millis: u64::try_from(evidence.checked_at_unix_millis).unwrap_or(u64::MAX),
        head: evidence.head,
        source_dirty: evidence.source_dirty,
        changes: evidence
            .changes
            .into_iter()
            .map(|change| ReviewSessionWorkingTreeChangeOutput {
                index_status: change.index_status.to_string(),
                worktree_status: change.worktree_status.to_string(),
                path: change.path.into(),
                previous_path: change.previous_path.map(Into::into),
                review_evidence_only: change.review_evidence_only,
            })
            .collect(),
        diagnostics: evidence.diagnostics.into_iter().map(Into::into).collect(),
    }
}
