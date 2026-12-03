use super::ReviewSessionFreshnessOutput;
use super::ReviewSessionRepositoryRelationshipKindOutput;
use super::ReviewSessionRepositoryRelationshipOutput;
use super::ReviewSessionStatusOutput;
use super::read_review_document::read_review_document_at;
use super::repository_relationships::inspect_repository_relationships;
use super::review_paths::resolve_review_document_path;
use super::review_session_status_output::REVIEW_NOT_COMPLETE_EXIT_CODE;
use crate::cli::output::CliOutput;
use facet::Facet;
use figue::{self as args};
use sfm_release_review::release_review_source_probe::read_bindings;
use sfm_release_review::release_review_v1;
use sfm_release_review::release_review_v1::CompletionReportV1;
use sfm_release_review::release_review_v1::CompletionStatusV1;
use std::path::Path;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct ReviewSessionStatusArgs {
    /// Portable `sfm.release-review/1` JSON document.
    #[facet(args::named)]
    pub file: PathBuf,
}

impl ReviewSessionStatusArgs {
    pub(super) fn invoke_freshness_in(self, invocation_dir: &Path) -> eyre::Result<CliOutput> {
        let review_path = resolve_review_document_path(invocation_dir, &self.file);
        let bindings = read_bindings(&review_path)?;
        Ok(CliOutput::facet(ReviewSessionFreshnessOutput {
            schema: "sfm.release-review-freshness/1".to_owned(),
            repository_relationships: inspect_repository_relationships(
                invocation_dir,
                &review_path,
                &bindings,
            )?,
        }))
    }

    pub(super) fn invoke_in(self, invocation_dir: &Path) -> eyre::Result<CliOutput> {
        let review_path = resolve_review_document_path(invocation_dir, &self.file);
        let document = read_review_document_at(&review_path)?;
        let report = release_review_v1::completion(&document)?;
        let repository_relationships = inspect_repository_relationships(
            invocation_dir,
            &review_path,
            &document.repository_bindings,
        )?;
        let repository_diverged = repository_relationships.iter().any(|relationship| {
            if relationship.candidate_id.is_some() {
                return relationship.capture_scope_matches != Some(true);
            }
            matches!(
                relationship.classification,
                ReviewSessionRepositoryRelationshipKindOutput::SourceAffectingDivergence
            ) || relationship
                .working_tree
                .as_ref()
                .is_none_or(|tree| tree.source_dirty != Some(false))
        });
        Ok(Self::status_output(
            report,
            repository_relationships,
            repository_diverged,
        ))
    }

    fn status_output(
        report: CompletionReportV1,
        repository_relationships: Vec<ReviewSessionRepositoryRelationshipOutput>,
        repository_diverged: bool,
    ) -> CliOutput {
        let status = if repository_diverged {
            CompletionStatusV1::Stale
        } else {
            report.status
        };
        let mut diagnostics = Vec::new();
        for relationship in &repository_relationships {
            diagnostics.extend(relationship.diagnostics.iter().map(|diagnostic| {
                format!(
                    "repository lane '{}' ({}): {}: {}",
                    relationship.lane_id,
                    relationship.repository_id,
                    diagnostic.code,
                    diagnostic.message
                )
            }));
            if let Some(tree) = &relationship.working_tree {
                if tree.source_dirty == Some(true) {
                    diagnostics.push(format!(
                        "repository lane '{}' has local source changes outside the pinned review; existing approvals still describe their original content", relationship.lane_id));
                }
                diagnostics.extend(tree.diagnostics.iter().map(|diagnostic| {
                    format!(
                        "repository lane '{}' working-tree check: {}: {}",
                        relationship.lane_id, diagnostic.code, diagnostic.message
                    )
                }));
            }
        }
        let exit_code = if matches!(
            status,
            CompletionStatusV1::InProgress | CompletionStatusV1::Stale
        ) {
            REVIEW_NOT_COMPLETE_EXIT_CODE
        } else {
            0
        };
        CliOutput::facet_with_status(
            ReviewSessionStatusOutput {
                schema: "sfm.release-review-status/1".to_owned(),
                status,
                document_completion_status: report.status,
                completion: report,
                repository_relationships,
                diagnostics,
            },
            exit_code,
        )
    }
}
