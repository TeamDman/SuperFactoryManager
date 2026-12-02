use super::ReleaseReviewDocumentV1;
use super::comment_ranges::original_ranges;
use super::unit_intersections::units_intersecting;
use crate::review_session_v2::CommentEvaluationV2;
use crate::review_session_v2::CommentV2;
use crate::review_session_v2::EvaluationStatusV2;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

pub(super) fn unresolved_units(
    document: &ReleaseReviewDocumentV1,
    comments: &BTreeMap<String, &CommentV2>,
    evaluations: &BTreeMap<String, CommentEvaluationV2>,
) -> BTreeSet<String> {
    let mut answer = BTreeSet::new();
    for comment in comments.values() {
        let Some(evaluation) = evaluations.get(&comment.id) else {
            continue;
        };
        if matches!(
            evaluation.status,
            EvaluationStatusV2::ResolvedExactly
                | EvaluationStatusV2::ResolvedWithRelocation
                | EvaluationStatusV2::CandidatePinned
        ) {
            continue;
        }
        answer.extend(units_intersecting(
            document,
            &original_ranges(&comment.target),
        ));
    }
    answer
}
