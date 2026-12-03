use super::ReviewSessionRepositoryRelationshipOutput;
use facet::Facet;
use sfm_release_review::release_review_v1::CompletionReportV1;
use sfm_release_review::release_review_v1::CompletionStatusV1;

#[derive(Debug, Facet)]
pub struct ReviewSessionStatusOutput {
    pub schema: String,
    /// Effective status after fail-closed ambient-repository classification.
    pub status: CompletionStatusV1,
    /// Completion derived solely from the immutable review document.
    pub document_completion_status: CompletionStatusV1,
    pub completion: CompletionReportV1,
    pub repository_relationships: Vec<ReviewSessionRepositoryRelationshipOutput>,
    pub diagnostics: Vec<String>,
}

pub(super) const REVIEW_NOT_COMPLETE_EXIT_CODE: u8 = 5;
