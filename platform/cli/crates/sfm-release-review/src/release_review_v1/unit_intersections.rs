use super::ReleaseReviewDocumentV1;
use super::Utf8RangeV1;
use crate::review_session_v1::DocumentRangeV1;
use std::collections::BTreeSet;

pub(super) fn units_intersecting(
    document: &ReleaseReviewDocumentV1,
    ranges: &[DocumentRangeV1],
) -> BTreeSet<String> {
    document
        .review_units
        .iter()
        .filter(|unit| {
            ranges.iter().any(|range| {
                unit_side_matches(
                    unit.before_document_revision_id.as_deref(),
                    &unit.before_ranges,
                    range,
                ) || unit_side_matches(
                    unit.after_document_revision_id.as_deref(),
                    &unit.after_ranges,
                    range,
                )
            })
        })
        .map(|unit| unit.id.clone())
        .collect()
}

fn unit_side_matches(
    document_revision_id: Option<&str>,
    unit_ranges: &[Utf8RangeV1],
    comment_range: &DocumentRangeV1,
) -> bool {
    if document_revision_id != Some(comment_range.document_revision_id.as_str()) {
        return false;
    }
    unit_ranges.is_empty()
        || unit_ranges.iter().any(|unit_range| {
            ranges_overlap(
                unit_range.start_byte,
                unit_range.end_byte,
                comment_range.start_byte,
                comment_range.end_byte,
            )
        })
}

fn ranges_overlap(
    first_start: usize,
    first_end: usize,
    second_start: usize,
    second_end: usize,
) -> bool {
    if first_start == first_end || second_start == second_end {
        first_start <= second_end && second_start <= first_end
    } else {
        first_start.max(second_start) < first_end.min(second_end)
    }
}
