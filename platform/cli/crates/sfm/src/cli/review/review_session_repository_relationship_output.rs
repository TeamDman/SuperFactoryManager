use super::ReviewSessionGitPathWitnessOutput;
use super::ReviewSessionRepositoryDiagnosticOutput;
use super::ReviewSessionRepositoryRelationshipKindOutput;
use super::ReviewSessionWorkingTreeOutput;
use facet::Facet;
use sfm_release_review::release_review_git;
use sfm_release_review::release_review_v1;

#[derive(Debug, Facet)]
pub struct ReviewSessionRepositoryRelationshipOutput {
    pub schema: String,
    pub lane_id: String,
    pub repository_id: String,
    pub root_hint: String,
    pub repository_root: String,
    #[facet(skip_serializing_if = Option::is_none)]
    pub candidate_commit: Option<String>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub candidate_id: Option<String>,
    /// Captured scope comparison is independent of ambient commit ancestry.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub capture_scope_matches: Option<bool>,
    #[facet(skip_serializing_if = Option::is_none)]
    pub ambient_head: Option<String>,
    pub classification: ReviewSessionRepositoryRelationshipKindOutput,
    #[facet(skip_serializing_if = Option::is_none)]
    pub candidate_is_ancestor: Option<bool>,
    pub intervening_commits: Vec<String>,
    pub permitted_review_evidence_paths: Vec<String>,
    pub changed_paths: Vec<ReviewSessionGitPathWitnessOutput>,
    pub source_affecting_paths: Vec<ReviewSessionGitPathWitnessOutput>,
    pub diagnostics: Vec<ReviewSessionRepositoryDiagnosticOutput>,
    /// Separate from the commit-ancestry classification; populated by status checks.
    #[facet(skip_serializing_if = Option::is_none)]
    pub working_tree: Option<ReviewSessionWorkingTreeOutput>,
}

pub(super) fn repository_relationship_output(
    binding: &release_review_v1::RepositoryBindingV1,
    relationship: release_review_git::AmbientRepositoryRelationship,
) -> ReviewSessionRepositoryRelationshipOutput {
    ReviewSessionRepositoryRelationshipOutput {
        schema: relationship.schema.to_owned(),
        lane_id: binding.lane_id.clone(),
        repository_id: binding.repository_id.clone(),
        root_hint: binding.root_hint.clone(),
        repository_root: relationship.repository_root,
        candidate_commit: Some(relationship.candidate_commit),
        candidate_id: None,
        capture_scope_matches: None,
        ambient_head: relationship.ambient_head,
        classification: relationship.classification.into(),
        candidate_is_ancestor: relationship.candidate_is_ancestor,
        intervening_commits: relationship.intervening_commits,
        permitted_review_evidence_paths: relationship.permitted_review_evidence_paths,
        changed_paths: relationship
            .changed_paths
            .into_iter()
            .map(Into::into)
            .collect(),
        source_affecting_paths: relationship
            .source_affecting_paths
            .into_iter()
            .map(Into::into)
            .collect(),
        diagnostics: relationship
            .diagnostics
            .into_iter()
            .map(Into::into)
            .collect(),
        working_tree: None,
    }
}
