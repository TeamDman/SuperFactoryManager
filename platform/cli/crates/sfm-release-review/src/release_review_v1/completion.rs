use super::CompletionReportV1;
use super::CompletionStatusV1;
use super::CompletionWitnessesV1;
use super::ReleaseReviewDocumentV1;
use super::query_context::QueryContext;
use super::query_parser::QueryParser;
use super::query_set_operations::set_difference;
use super::semantic_state_hash;
use super::validate_document::validate;
use crate::review_session_v2::evaluate_all;
use eyre::Result;
use eyre::eyre;

/// Compute fail-closed review readiness and the non-circular semantic hash.
///
/// Deferral grants no approval. Deferred units without effective approval remain
/// in `remaining` and block readiness, and deferred IDs are reported as witnesses.
///
/// # Errors
///
/// Returns an error when the document is invalid or cannot be canonicalized.
pub fn completion(document: &ReleaseReviewDocumentV1) -> Result<CompletionReportV1> {
    validate(document)?;
    let evaluations = evaluate_all(&document.review_session)?;
    let context = QueryContext::new_unchecked(document, evaluations);
    let remaining = set_difference(&context.domain, &context.approved_effective);
    let mut diagnostics = Vec::new();
    if !context.stale_producer.is_empty() {
        diagnostics.push("Producer generations are stale".to_owned());
    }
    if !context.blocking.is_empty() {
        diagnostics.push("Blocking comments remain".to_owned());
    }
    if !context.suspended.is_empty() {
        diagnostics.push("Raw approval is suspended by current evaluation".to_owned());
    }
    if !context.missing.is_empty() {
        diagnostics.push("Comments have missing or ambiguous targets".to_owned());
    }
    if !remaining.is_empty() {
        diagnostics.push("Review units remain without effective approval".to_owned());
    }
    if context.surface_coverage.iter().any(|unit| !unit.bounded) {
        diagnostics.push("Some review operations lack a fully materialized nonempty source domain; byte approval cannot complete them".to_owned());
    }
    let stale_query_revision = active_query_revision_stale(document)?;
    if stale_query_revision {
        diagnostics.push(
            "Active named-query revision differs from its persisted work-queue expression"
                .to_owned(),
        );
    }

    let review_semantic_state_hash = semantic_state_hash(document)?;
    let has_attestations = !document.completion_attestations.is_empty();
    let has_matching_attestation = document
        .completion_attestations
        .iter()
        .any(|attestation| attestation.review_semantic_state_hash == review_semantic_state_hash);
    let stale_attestation = has_attestations && !has_matching_attestation;
    if stale_attestation {
        diagnostics
            .push("Completion attestations do not match the current semantic state".to_owned());
    }
    let stale = !context.stale_producer.is_empty() || stale_attestation || stale_query_revision;
    let ready = !stale
        && remaining.is_empty()
        && context.blocking.is_empty()
        && context.suspended.is_empty()
        && context.missing.is_empty();
    let attested = ready && has_matching_attestation;
    let status = if stale {
        CompletionStatusV1::Stale
    } else if attested {
        CompletionStatusV1::Complete
    } else if ready {
        CompletionStatusV1::ReadyForMaintainerAttestation
    } else {
        CompletionStatusV1::InProgress
    };
    let witnesses = CompletionWitnessesV1 {
        changed_domain: context.domain.iter().cloned().collect(),
        approved_raw: context.approved_raw.iter().cloned().collect(),
        approved_effective: context.approved_effective.iter().cloned().collect(),
        remaining: remaining.iter().cloned().collect(),
        blocking: context.blocking.iter().cloned().collect(),
        suspended: context.suspended.iter().cloned().collect(),
        missing: context.missing.iter().cloned().collect(),
        deferred: context.deferred.iter().cloned().collect(),
        unsupported: context.unsupported.iter().cloned().collect(),
        stale_producer: context.stale_producer.iter().cloned().collect(),
    };
    Ok(CompletionReportV1 {
        schema: "sfm.release-review-status/2".to_owned(),
        status,
        review_semantic_state_hash,
        changed_domain: context.domain.len(),
        approved_raw: context.approved_raw.len(),
        approved_effective: context.approved_effective.len(),
        remaining: remaining.len(),
        blocking: context.blocking.len(),
        suspended: context.suspended.len(),
        missing: context.missing.len(),
        deferred: context.deferred.len(),
        unsupported: context.unsupported.len(),
        stale_producer: context.stale_producer.len(),
        witnesses,
        diagnostics,
        surface_coverage: context.surface_coverage,
    })
}

fn active_query_revision_stale(document: &ReleaseReviewDocumentV1) -> Result<bool> {
    let (Some(active_id), Some(captured_expression)) = (
        document.resume_state.active_query_id.as_deref(),
        document.resume_state.active_query_expression.as_deref(),
    ) else {
        return Ok(false);
    };
    let current = document
        .named_queries
        .iter()
        .find(|query| query.id == active_id)
        .ok_or_else(|| eyre!("unknown active named query '{active_id}'"))?;
    Ok(QueryParser::parse(&current.expression)?.normalized()
        != QueryParser::parse(captured_expression)?.normalized())
}

#[cfg(test)]
mod tests {
    use super::super::CompletionAttestationV1;
    use super::super::CompletionStatusV1;
    use super::super::CompletionWitnessesV1;
    use super::super::ReleaseReviewDocumentV1;
    use super::super::SurfaceKindV1;
    use super::super::Utf8RangeV1;
    use super::super::completion;
    use super::super::semantic_state_hash;
    use super::super::test_fixtures::fully_reviewed_document;
    use super::super::test_fixtures::literal_comment;
    use super::super::test_support::exact_document;
    use super::super::test_support::in_progress_document;
    use super::super::test_support::stale_document;

    fn completion_witness_matrix_document() -> ReleaseReviewDocumentV1 {
        let mut document = exact_document();
        let after = document.review_session.revision_lanes[0].after.documents[0].clone();
        let template = document.review_units[0].clone();
        let unit = |id: &str,
                    start_byte: usize,
                    surface_kind: SurfaceKindV1,
                    producer_generation: &str| {
            let mut unit = template.clone();
            unit.id = id.to_owned();
            unit.before_document_revision_id = None;
            unit.before_ranges.clear();
            unit.after_ranges = vec![Utf8RangeV1 {
                start_byte,
                end_byte: start_byte + 1,
            }];
            unit.surface_kind = surface_kind;
            unit.limitation = (surface_kind == SurfaceKindV1::Unsupported)
                .then(|| "structural analysis unavailable".to_owned());
            unit.producer_generation = producer_generation.to_owned();
            unit
        };
        document.review_units = vec![
            unit("unit-approved", 0, SurfaceKindV1::Declaration, "1"),
            unit("unit-blocking", 2, SurfaceKindV1::Declaration, "1"),
            unit("unit-deferred", 4, SurfaceKindV1::Declaration, "1"),
            unit("unit-missing", 6, SurfaceKindV1::Declaration, "1"),
            unit("unit-remaining", 8, SurfaceKindV1::Declaration, "1"),
            unit("unit-stale", 10, SurfaceKindV1::Declaration, "2"),
            unit("unit-suspended", 12, SurfaceKindV1::Declaration, "1"),
            unit("unit-unsupported", 14, SurfaceKindV1::Unsupported, "1"),
        ];
        document.review_session.comments = vec![
            literal_comment(&after, "comment-approved", "#approved", 0, 1, None),
            literal_comment(&after, "comment-blocking", "#needs-change", 2, 3, None),
            literal_comment(
                &after,
                "comment-missing",
                "unresolved target",
                6,
                7,
                Some("f".repeat(64)),
            ),
            literal_comment(
                &after,
                "comment-suspended",
                "#approved #problem",
                12,
                13,
                None,
            ),
        ];
        document.selector_bindings.clear();
        document.migration_reports.clear();
        document.resume_state.current_unit_id = Some("unit-deferred".to_owned());
        document.resume_state.deferred_unit_ids = vec!["unit-deferred".to_owned()];
        document
    }

    #[test]
    fn zero_change_lane_is_ready_with_exact_empty_completion_witnesses() {
        let mut document = exact_document();
        document.review_session.comments.clear();
        document.review_units.clear();
        document.selector_bindings.clear();
        document.migration_reports.clear();
        document.resume_state.current_unit_id = None;
        document.resume_state.deferred_unit_ids.clear();

        let report = completion(&document).expect("zero-change completion");
        assert_eq!(
            report.status,
            CompletionStatusV1::ReadyForMaintainerAttestation
        );
        assert_eq!(report.changed_domain, 0);
        assert_eq!(report.approved_raw, 0);
        assert_eq!(report.approved_effective, 0);
        assert_eq!(report.remaining, 0);
        assert_eq!(report.blocking, 0);
        assert_eq!(report.suspended, 0);
        assert_eq!(report.missing, 0);
        assert_eq!(report.deferred, 0);
        assert_eq!(report.unsupported, 0);
        assert_eq!(report.stale_producer, 0);
        assert_eq!(
            report.witnesses,
            CompletionWitnessesV1 {
                changed_domain: Vec::new(),
                approved_raw: Vec::new(),
                approved_effective: Vec::new(),
                remaining: Vec::new(),
                blocking: Vec::new(),
                suspended: Vec::new(),
                missing: Vec::new(),
                deferred: Vec::new(),
                unsupported: Vec::new(),
                stale_producer: Vec::new(),
            }
        );
        assert_eq!(report.diagnostics.len(), 0);
    }

    #[test]
    fn completion_reports_exact_sorted_witness_lists_for_every_kernel_category() {
        let report =
            completion(&completion_witness_matrix_document()).expect("completion witness matrix");
        assert_eq!(report.status, CompletionStatusV1::Stale);
        assert_eq!(report.changed_domain, 8);
        assert_eq!(report.approved_raw, 2);
        assert_eq!(report.approved_effective, 1);
        assert_eq!(report.remaining, 7);
        assert_eq!(report.blocking, 2);
        assert_eq!(report.suspended, 1);
        assert_eq!(report.missing, 1);
        assert_eq!(report.deferred, 1);
        assert_eq!(report.unsupported, 1);
        assert_eq!(report.stale_producer, 1);
        assert_eq!(
            report.witnesses,
            CompletionWitnessesV1 {
                changed_domain: vec![
                    "unit-approved".to_owned(),
                    "unit-blocking".to_owned(),
                    "unit-deferred".to_owned(),
                    "unit-missing".to_owned(),
                    "unit-remaining".to_owned(),
                    "unit-stale".to_owned(),
                    "unit-suspended".to_owned(),
                    "unit-unsupported".to_owned(),
                ],
                approved_raw: vec!["unit-approved".to_owned(), "unit-suspended".to_owned(),],
                approved_effective: vec!["unit-approved".to_owned()],
                remaining: vec![
                    "unit-blocking".to_owned(),
                    "unit-deferred".to_owned(),
                    "unit-missing".to_owned(),
                    "unit-remaining".to_owned(),
                    "unit-stale".to_owned(),
                    "unit-suspended".to_owned(),
                    "unit-unsupported".to_owned(),
                ],
                blocking: vec!["unit-blocking".to_owned(), "unit-suspended".to_owned(),],
                suspended: vec!["unit-suspended".to_owned()],
                missing: vec!["unit-missing".to_owned()],
                deferred: vec!["unit-deferred".to_owned()],
                unsupported: vec!["unit-unsupported".to_owned()],
                stale_producer: vec!["unit-stale".to_owned()],
            }
        );
    }

    #[test]
    fn candidate_change_before_resume_stales_attestation_without_moving_cursor() {
        let mut document = exact_document();
        let original_cursor = document.resume_state.clone();
        let baseline = semantic_state_hash(&document).expect("baseline semantic state");
        document
            .completion_attestations
            .push(CompletionAttestationV1 {
                id: "attestation-1".to_owned(),
                review_semantic_state_hash: baseline.clone(),
                maintainer: "maintainer".to_owned(),
                attested_at: "2026-08-23T00:00:00-04:00".to_owned(),
                statement: "I reviewed the pinned release domain.".to_owned(),
            });

        document.repository_bindings[0].candidate_commit = Some("a".repeat(40));
        document.repository_bindings[0].candidate_tree = Some("b".repeat(40));
        assert_eq!(document.resume_state, original_cursor);
        assert_ne!(
            semantic_state_hash(&document).expect("changed candidate semantic state"),
            baseline
        );
        let report = completion(&document).expect("candidate change completion");
        assert_eq!(report.status, CompletionStatusV1::Stale);
        assert!(report.diagnostics.iter().any(|diagnostic| {
            diagnostic == "Completion attestations do not match the current semantic state"
        }));
    }

    #[test]
    fn changed_named_query_revision_is_explicitly_stale_before_or_after_attestation() {
        let mut document = exact_document();
        document.resume_state.active_query_expression =
            Some(document.named_queries[0].expression.clone());
        let original_resume = document.resume_state.clone();
        let baseline = semantic_state_hash(&document).expect("baseline semantic state");
        document.named_queries[0].expression = "remaining intersect 1.19.2 HEAD".to_owned();
        assert_eq!(document.resume_state, original_resume);
        let unattested = completion(&document).expect("unattested changed query completion");
        assert_eq!(unattested.status, CompletionStatusV1::Stale);
        assert!(unattested.diagnostics.iter().any(|diagnostic| {
            diagnostic
                == "Active named-query revision differs from its persisted work-queue expression"
        }));

        document
            .completion_attestations
            .push(CompletionAttestationV1 {
                id: "attestation-1".to_owned(),
                review_semantic_state_hash: baseline,
                maintainer: "maintainer".to_owned(),
                attested_at: "2026-08-23T00:00:00-04:00".to_owned(),
                statement: "I reviewed the pinned release domain.".to_owned(),
            });
        let report = completion(&document).expect("changed query completion");
        assert_eq!(report.status, CompletionStatusV1::Stale);
        assert!(report.diagnostics.iter().any(|diagnostic| {
            diagnostic == "Completion attestations do not match the current semantic state"
        }));
    }

    #[test]
    fn completion_is_ready_complete_in_progress_or_stale_fail_closed() {
        let ready_document = fully_reviewed_document();
        let ready = completion(&ready_document).expect("ready completion");
        assert_eq!(
            ready.status,
            CompletionStatusV1::ReadyForMaintainerAttestation
        );

        let mut complete_document = ready_document.clone();
        complete_document
            .completion_attestations
            .push(CompletionAttestationV1 {
                id: "attestation-1".to_owned(),
                review_semantic_state_hash: ready.review_semantic_state_hash,
                maintainer: "maintainer".to_owned(),
                attested_at: "2026-08-23T00:00:00-04:00".to_owned(),
                statement: "I reviewed the pinned release domain.".to_owned(),
            });
        assert_eq!(
            completion(&complete_document)
                .expect("complete status")
                .status,
            CompletionStatusV1::Complete
        );

        assert_eq!(
            completion(&in_progress_document())
                .expect("in-progress status")
                .status,
            CompletionStatusV1::InProgress
        );

        let stale = completion(&stale_document()).expect("stale status");
        assert_eq!(stale.status, CompletionStatusV1::Stale);
        assert_eq!(stale.stale_producer, 1);

        let mut invalid_attestation = complete_document;
        invalid_attestation.completion_attestations[0].attested_at = "tomorrow".to_owned();
        drop(completion(&invalid_attestation).unwrap_err());
    }

    #[test]
    fn completion_is_stale_when_attestation_no_longer_matches_semantic_state() {
        let mut document = fully_reviewed_document();
        let attested_hash = semantic_state_hash(&document).expect("attested semantic state");
        document
            .completion_attestations
            .push(CompletionAttestationV1 {
                id: "attestation-1".to_owned(),
                review_semantic_state_hash: attested_hash.clone(),
                maintainer: "maintainer".to_owned(),
                attested_at: "2026-08-23T00:00:00-04:00".to_owned(),
                statement: "I reviewed the pinned release domain.".to_owned(),
            });
        assert_eq!(
            completion(&document).expect("matching attestation").status,
            CompletionStatusV1::Complete
        );

        document.review_session.comments[0]
            .text
            .push_str(" with a semantic amendment");
        assert_ne!(
            semantic_state_hash(&document).expect("amended semantic state"),
            attested_hash,
            "attestations must remain outside the hash while semantic inputs remain inside it"
        );

        let stale = completion(&document).expect("stale attestation report");
        assert_eq!(stale.status, CompletionStatusV1::Stale);
        assert_eq!(stale.stale_producer, 0);
        assert!(stale.diagnostics.iter().any(|diagnostic| {
            diagnostic == "Completion attestations do not match the current semantic state"
        }));
    }
}
