use super::ReleaseReviewDocumentV1;
use super::change_operation_v1::operation_name;
use super::relative_path::normalize_relative_path;
use super::review_unit_v1::canonical_unit_path;
use super::review_unit_v1::first_range_start;
use crate::review_session_v2::canonicalize as canonicalize_session;
use eyre::Result;

pub(super) fn canonicalize(document: &mut ReleaseReviewDocumentV1) -> Result<()> {
    canonicalize_session(&mut document.review_session)?;

    for binding in &mut document.repository_bindings {
        for path in &mut binding.review_evidence_paths {
            *path = normalize_relative_path(path);
        }
        binding.review_evidence_paths.sort();
    }
    document
        .repository_bindings
        .sort_by(|left, right| left.lane_id.cmp(&right.lane_id));

    for corpus in &mut document.corpus_documents {
        corpus.path = normalize_relative_path(&corpus.path);
    }
    document.corpus_documents.sort_by(|left, right| {
        (
            left.lane_id.as_str(),
            left.snapshot_side,
            left.path.as_str(),
            left.id.as_str(),
        )
            .cmp(&(
                right.lane_id.as_str(),
                right.snapshot_side,
                right.path.as_str(),
                right.id.as_str(),
            ))
    });

    for unit in &mut document.review_units {
        unit.path_before = unit
            .path_before
            .take()
            .map(|path| normalize_relative_path(&path));
        unit.path_after = unit
            .path_after
            .take()
            .map(|path| normalize_relative_path(&path));
        unit.before_ranges.sort();
        unit.after_ranges.sort();
    }
    document.review_units.sort_by(|left, right| {
        (
            left.lane_id.as_str(),
            canonical_unit_path(left),
            operation_name(left.operation),
            first_range_start(left),
            left.id.as_str(),
        )
            .cmp(&(
                right.lane_id.as_str(),
                canonical_unit_path(right),
                operation_name(right.operation),
                first_range_start(right),
                right.id.as_str(),
            ))
    });

    for binding in &mut document.selector_bindings {
        binding
            .selected_proposal
            .semantic_provenance
            .sort_by(|left, right| left.key.cmp(&right.key));
    }
    document
        .selector_bindings
        .sort_by(|left, right| left.comment_id.cmp(&right.comment_id));
    document
        .migration_reports
        .sort_by(|left, right| left.id.cmp(&right.id));
    document
        .named_queries
        .sort_by(|left, right| left.id.cmp(&right.id));
    document.resume_state.deferred_unit_ids.sort();
    document
        .producer_generations
        .sort_by(|left, right| left.producer_id.cmp(&right.producer_id));
    document
        .completion_attestations
        .sort_by(|left, right| left.id.cmp(&right.id));
    Ok(())
}
