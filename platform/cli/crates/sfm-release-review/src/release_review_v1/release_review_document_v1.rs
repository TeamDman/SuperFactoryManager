use super::CommentSelectorBindingV1;
use super::CompletionAttestationV1;
use super::CorpusDocumentV1;
use super::MigrationReportV1;
use super::NamedQueryV1;
use super::ProducerGenerationV1;
use super::RepositoryBindingV1;
use super::ResumeStateV1;
use super::ReviewUnitV1;
use crate::review_session_v2::ReviewSessionV2;
use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct ReleaseReviewDocumentV1 {
    pub schema: String,
    pub review_session: ReviewSessionV2,
    pub repository_bindings: Vec<RepositoryBindingV1>,
    pub corpus_documents: Vec<CorpusDocumentV1>,
    pub review_units: Vec<ReviewUnitV1>,
    pub selector_bindings: Vec<CommentSelectorBindingV1>,
    pub migration_reports: Vec<MigrationReportV1>,
    pub named_queries: Vec<NamedQueryV1>,
    pub resume_state: ResumeStateV1,
    pub producer_generations: Vec<ProducerGenerationV1>,
    pub completion_attestations: Vec<CompletionAttestationV1>,
}
