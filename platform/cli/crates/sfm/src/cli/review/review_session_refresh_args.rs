use super::ReviewSessionRefreshDiagnosticOutput;
use super::ReviewSessionRefreshOutcomeOutput;
use super::ReviewSessionRefreshOutput;
use super::ReviewSessionRepositoryRelationshipOutput;
use super::replace_existing_error::write_existing_atomically_if_unchanged;
use super::review_paths::resolve_bound_repository_root;
use super::review_paths::resolve_review_document_path;
use super::review_session_repository_relationship_output::repository_relationship_output;
use super::review_session_status_output::REVIEW_NOT_COMPLETE_EXIT_CODE;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue::{self as args};
use sfm_release_review::release_review_git;
use sfm_release_review::release_review_materialize;
use sfm_release_review::release_review_v1;
use std::fs::canonicalize;
use std::fs::read_to_string;
use std::path::Path;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct ReviewSessionRefreshArgs {
    /// Existing portable `.sfm-review.json` document to refresh in place.
    #[facet(args::named)]
    pub file: PathBuf,
}

impl ReviewSessionRefreshArgs {
    #[expect(
        clippy::too_many_lines,
        reason = "the guarded read-classify-produce-merge-replace transaction remains visibly auditable"
    )]
    pub(super) fn invoke_in(self, invocation_dir: &Path) -> eyre::Result<CliOutput> {
        let review_path = resolve_review_document_path(invocation_dir, &self.file);
        let display_path = review_path.to_string_lossy().into_owned();
        let original = match read_to_string(&review_path) {
            Ok(original) => original,
            Err(error) => {
                return Ok(refresh_refused(
                    display_path,
                    None,
                    "refresh.document-unavailable",
                    format!(
                        "could not read release-review document {}: {error}",
                        review_path.display()
                    ),
                ));
            }
        };
        let existing = match release_review_v1::parse(&original) {
            Ok(document) => document,
            Err(error) => {
                return Ok(refresh_refused(
                    display_path,
                    None,
                    "refresh.document-invalid",
                    format!(
                        "could not parse release-review document {}: {error:#}",
                        review_path.display()
                    ),
                ));
            }
        };
        if existing.repository_bindings.len() != 1 {
            return Ok(refresh_refused(
                display_path,
                None,
                "refresh.repository-binding-cardinality",
                format!(
                    "refresh currently requires exactly one pinned repository binding; found {}",
                    existing.repository_bindings.len()
                ),
            ));
        }
        let binding = &existing.repository_bindings[0];
        if binding.working_tree_capture.is_some() {
            return Ok(refresh_refused(display_path, None, "refresh.immutable-working-tree-capture",
                "A saved working-tree capture is immutable. Create a new review to capture current files; existing comments are not retargeted.".to_owned()));
        }
        let repository_root = resolve_bound_repository_root(invocation_dir, &review_path, binding);
        let relationship = release_review_git::classify_ambient_repository_relationship(
            &repository_root,
            binding.git_candidate()?,
            &binding.review_evidence_paths,
        );
        let relationship_diagnostics = relationship
            .diagnostics
            .iter()
            .map(|diagnostic| ReviewSessionRefreshDiagnosticOutput {
                code: diagnostic.code.clone(),
                message: diagnostic.message.clone(),
            })
            .collect::<Vec<_>>();
        let relationship_is_safe = matches!(
            relationship.classification,
            release_review_git::AmbientRepositoryRelationshipKind::Exact
                | release_review_git::AmbientRepositoryRelationshipKind::ReviewEvidenceOnly
        );
        let relationship_output = repository_relationship_output(binding, relationship);
        if !relationship_is_safe {
            return Ok(refresh_refused(
                display_path,
                Some(relationship_output),
                "refresh.repository-diverged",
                format!(
                    "ambient repository does not safely reproduce pinned candidate {}; check out the candidate or retain only commits touching declared review-evidence paths",
                    binding.git_candidate()?
                ),
            ));
        }

        let repository_root = match canonicalize(&repository_root) {
            Ok(root) => root,
            Err(error) => {
                return Ok(refresh_refused(
                    display_path,
                    Some(relationship_output),
                    "refresh.repository-root-unavailable",
                    format!(
                        "could not canonicalize bound repository root {}: {error}",
                        repository_root.display()
                    ),
                ));
            }
        };
        let review_path_canonical = match canonicalize(&review_path) {
            Ok(path) => path,
            Err(error) => {
                return Ok(refresh_refused(
                    display_path,
                    Some(relationship_output),
                    "refresh.review-path-unavailable",
                    format!(
                        "could not canonicalize release-review path {}: {error}",
                        review_path.display()
                    ),
                ));
            }
        };
        let Ok(relative_review_path) = review_path_canonical.strip_prefix(&repository_root) else {
            return Ok(refresh_refused(
                display_path,
                Some(relationship_output),
                "refresh.review-path-outside-repository",
                format!(
                    "release-review path {} is outside bound repository {}",
                    review_path_canonical.display(),
                    repository_root.display()
                ),
            ));
        };
        let relative_review_path = relative_review_path.to_string_lossy().replace('\\', "/");
        if !binding
            .review_evidence_paths
            .iter()
            .any(|path| path == &relative_review_path)
        {
            return Ok(refresh_refused(
                display_path,
                Some(relationship_output),
                "refresh.review-path-not-authorized",
                format!(
                    "release-review path '{relative_review_path}' is not listed in review_evidence_paths"
                ),
            ));
        }

        let domain = match release_review_git::produce_git_review_domain(
            &repository_root,
            &binding.before_commit,
            binding.git_candidate()?,
        ) {
            Ok(domain) => domain,
            Err(error) => {
                return Ok(refresh_refused(
                    display_path,
                    Some(relationship_output),
                    "refresh.git-producer-failed",
                    format!("could not reproduce pinned Git review domain: {error}"),
                ));
            }
        };
        let config = release_review_materialize::ReleaseReviewMaterializeConfig {
            repository_root,
            lane_id: binding.lane_id.clone(),
            repository_id: binding.repository_id.clone(),
            root_hint: binding.root_hint.clone(),
            before_label: binding.before_label.clone(),
            before_revision: binding.before_commit.clone(),
            after_label: binding.after_label.clone(),
            candidate_revision: binding.git_candidate()?.to_owned(),
            review_evidence_path: relative_review_path,
        };
        let refreshed =
            match release_review_materialize::refresh_release_review(&existing, &domain, &config) {
                Ok(refreshed) => refreshed,
                Err(error) => {
                    return Ok(refresh_refused(
                        display_path,
                        Some(relationship_output),
                        error.code,
                        error.message,
                    ));
                }
            };
        let canonical = release_review_v1::to_canonical_json(&refreshed.document)?;
        if let Err(error) = write_existing_atomically_if_unchanged(
            &review_path,
            original.as_bytes(),
            canonical.as_bytes(),
        ) {
            return Ok(refresh_refused(
                display_path,
                Some(relationship_output),
                error.code(),
                error.to_string(),
            ));
        }
        let completion = release_review_v1::completion(&refreshed.document)?;
        let reconciliation = refreshed.reconciliation;
        Ok(CliOutput::facet(ReviewSessionRefreshOutput {
            schema: "sfm.release-review-refresh/1".to_owned(),
            outcome: ReviewSessionRefreshOutcomeOutput::Refreshed,
            file: display_path,
            repository_relationship: Some(relationship_output),
            previous_generation: Some(reconciliation.previous_generation),
            refreshed_generation: Some(reconciliation.refreshed_generation),
            active_units_added: reconciliation.active_units_added,
            active_units_updated: reconciliation.active_units_updated,
            active_units_unchanged: reconciliation.active_units_unchanged,
            retired_units_added: reconciliation.retired_units_added,
            retired_units_carried: reconciliation.retired_units_carried,
            generated_comments: reconciliation.generated_comments,
            human_comments_preserved: reconciliation.human_comments_preserved,
            selector_bindings_preserved: reconciliation.selector_bindings_preserved,
            migration_reports_preserved: reconciliation.migration_reports_preserved,
            named_queries_preserved: reconciliation.named_queries_preserved,
            deferred_units_preserved: reconciliation.deferred_units_preserved,
            completion_attestations_preserved: reconciliation.completion_attestations_preserved,
            completion_status: Some(completion.status),
            diagnostics: relationship_diagnostics,
        }))
    }
}

fn refresh_refused(
    file: String,
    repository_relationship: Option<ReviewSessionRepositoryRelationshipOutput>,
    code: &'static str,
    message: String,
) -> CliOutput {
    CliOutput::facet_with_status(
        ReviewSessionRefreshOutput {
            schema: "sfm.release-review-refresh/1".to_owned(),
            outcome: ReviewSessionRefreshOutcomeOutput::Refused,
            file,
            repository_relationship,
            previous_generation: None,
            refreshed_generation: None,
            active_units_added: 0,
            active_units_updated: 0,
            active_units_unchanged: 0,
            retired_units_added: 0,
            retired_units_carried: 0,
            generated_comments: 0,
            human_comments_preserved: 0,
            selector_bindings_preserved: 0,
            migration_reports_preserved: 0,
            named_queries_preserved: 0,
            deferred_units_preserved: 0,
            completion_attestations_preserved: 0,
            completion_status: None,
            diagnostics: vec![ReviewSessionRefreshDiagnosticOutput {
                code: code.to_owned(),
                message,
            }],
        },
        REVIEW_NOT_COMPLETE_EXIT_CODE,
    )
}
