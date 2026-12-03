use super::ReviewSessionRefreshDiagnosticOutput;
use super::ReviewSessionRefreshOutcomeOutput;
use super::ReviewSessionRepositoryRelationshipOutput;
use facet::Facet;
use sfm_release_review::release_review_v1::CompletionStatusV1;

#[derive(Debug, Facet)]
pub struct ReviewSessionRefreshOutput {
    pub schema: String,
    pub outcome: ReviewSessionRefreshOutcomeOutput,
    pub file: String,
    #[facet(skip_serializing_if = Option::is_none)]
    pub repository_relationship: Option<ReviewSessionRepositoryRelationshipOutput>,
    #[facet(skip_serializing_if = Option::is_none)]
    pub previous_generation: Option<String>,
    #[facet(skip_serializing_if = Option::is_none)]
    pub refreshed_generation: Option<String>,
    pub active_units_added: usize,
    pub active_units_updated: usize,
    pub active_units_unchanged: usize,
    pub retired_units_added: usize,
    pub retired_units_carried: usize,
    pub generated_comments: usize,
    pub human_comments_preserved: usize,
    pub selector_bindings_preserved: usize,
    pub migration_reports_preserved: usize,
    pub named_queries_preserved: usize,
    pub deferred_units_preserved: usize,
    pub completion_attestations_preserved: usize,
    #[facet(skip_serializing_if = Option::is_none)]
    pub completion_status: Option<CompletionStatusV1>,
    pub diagnostics: Vec<ReviewSessionRefreshDiagnosticOutput>,
}
