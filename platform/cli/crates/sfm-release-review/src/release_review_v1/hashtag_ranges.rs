use super::MigrationDecisionV1;
use super::ReleaseReviewDocumentV1;
use super::SelectorEvaluationStatusV1;
use super::comment_ranges::original_ranges;
use super::unit_intersections::units_intersecting;
use crate::review_session_v1::DocumentRangeV1;
use crate::review_session_v1::derived_hashtags;
use crate::review_session_v1::normalize;
use crate::review_session_v2::CommentEvaluationV2;
use crate::review_session_v2::CommentTargetV2;
use crate::review_session_v2::CommentV2;
use crate::review_session_v2::EvaluationStatusV2;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use unicode_normalization::UnicodeNormalization as _;

pub(super) fn hashtag_units(
    document: &ReleaseReviewDocumentV1,
    comments: &BTreeMap<String, &CommentV2>,
    evaluations: &BTreeMap<String, CommentEvaluationV2>,
    hashtag: &str,
    effective: bool,
) -> BTreeSet<String> {
    units_intersecting(
        document,
        &hashtag_ranges(document, comments, evaluations, hashtag, effective),
    )
}

pub(super) fn hashtag_ranges(
    document: &ReleaseReviewDocumentV1,
    comments: &BTreeMap<String, &CommentV2>,
    evaluations: &BTreeMap<String, CommentEvaluationV2>,
    hashtag: &str,
    effective: bool,
) -> Vec<DocumentRangeV1> {
    let mut answer = Vec::new();
    let approval = normalize_hashtag(&document.review_session.completion_policy.approval_hashtag);
    let blocking_tags = document
        .review_session
        .completion_policy
        .blocking_hashtags
        .iter()
        .map(|value| normalize_hashtag(value))
        .collect::<BTreeSet<_>>();
    for comment in comments.values() {
        let tags = derived_hashtags(&comment.text);
        if tags.iter().any(|tag| tag == "#archived") || !tags.iter().any(|tag| tag == hashtag) {
            continue;
        }
        let Some(evaluation) = evaluations.get(&comment.id) else {
            continue;
        };
        if effective {
            let CommentTargetV2::CommittedSelection {
                candidate_promotion,
                ..
            } = &comment.target
            else {
                continue;
            };
            if candidate_promotion.is_some() {
                continue;
            }
            if has_unresolved_migration_evidence(document, &comment.id) {
                continue;
            }
            let resolved = evaluation.status == EvaluationStatusV2::ResolvedExactly
                || (hashtag != approval
                    && evaluation.status == EvaluationStatusV2::ResolvedWithRelocation);
            if !resolved {
                continue;
            }
            if hashtag == approval && tags.iter().any(|tag| blocking_tags.contains(tag)) {
                continue;
            }
        }
        let ranges = if effective || !evaluation.ranges.is_empty() {
            evaluation.ranges.clone()
        } else {
            original_ranges(&comment.target)
        };
        answer.extend(ranges);
    }
    normalize(answer)
}

fn has_unresolved_migration_evidence(document: &ReleaseReviewDocumentV1, comment_id: &str) -> bool {
    document
        .selector_bindings
        .iter()
        .find(|binding| binding.comment_id == comment_id)
        .is_some_and(|binding| {
            document.migration_reports.iter().any(|report| {
                report.source_selector_id == binding.selected_proposal.id
                    && matches!(
                        report.decision,
                        MigrationDecisionV1::Unresolved | MigrationDecisionV1::Deferred
                    )
                    && report.candidate_evaluation.status != SelectorEvaluationStatusV1::Exact
            })
        })
}

pub(super) fn normalize_hashtag(value: &str) -> String {
    let value = value.nfc().collect::<String>().to_lowercase();
    if value.starts_with('#') {
        value
    } else {
        format!("#{value}")
    }
}
