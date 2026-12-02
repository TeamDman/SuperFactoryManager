use super::ReleaseReviewDocumentV1;
use super::ResumeStateV1;
use super::test_support::exact_document;
use crate::review_session_v1::DocumentRevisionV1;
use crate::review_session_v1::ProvenanceV1;
use crate::review_session_v1::SelectionRuleV1;
use crate::review_session_v1::sha256;
use crate::review_session_v2::CommentTargetV2;
use crate::review_session_v2::CommentV2;

pub(super) const JAVA_CANONICAL_FIXTURE: &str =
    include_str!("../../../../../../docs/architecture/fixtures/release-review-v1.json");

pub(super) fn zero_lane_document() -> ReleaseReviewDocumentV1 {
    let mut document = exact_document();
    document.review_session.revision_lanes.clear();
    document.review_session.comments.clear();
    document.repository_bindings.clear();
    document.corpus_documents.clear();
    document.review_units.clear();
    document.selector_bindings.clear();
    document.migration_reports.clear();
    document.named_queries.clear();
    document.resume_state = ResumeStateV1::empty();
    document.producer_generations.clear();
    document.completion_attestations.clear();
    document
}

pub(super) fn fully_reviewed_document() -> ReleaseReviewDocumentV1 {
    let mut document = exact_document();
    let before = document.review_session.revision_lanes[0].before.documents[0].clone();
    document.review_session.comments.push(literal_comment(
        &before,
        "test:approved-before",
        "#approved Explicit before-surface test evidence",
        0,
        before.text.len(),
        None,
    ));
    document
}

pub(super) fn literal_comment(
    document: &DocumentRevisionV1,
    id: &str,
    text: &str,
    start_byte: usize,
    end_byte: usize,
    selected_text_sha256: Option<String>,
) -> CommentV2 {
    CommentV2 {
        id: id.to_owned(),
        text: text.to_owned(),
        provenance: ProvenanceV1 {
            kind: "human".to_owned(),
            producer: "maintainer".to_owned(),
            version: "1".to_owned(),
            parent_comment_ids: Vec::new(),
        },
        target: CommentTargetV2::CommittedSelection {
            selection_rule: SelectionRuleV1::LiteralUtf8Range {
                document_revision_id: document.id.clone(),
                start_byte,
                end_byte,
                document_sha256: document.sha256.clone(),
                selected_text_sha256: selected_text_sha256
                    .unwrap_or_else(|| sha256(&document.text.as_bytes()[start_byte..end_byte])),
            },
            candidate_promotion: None,
        },
        forbidden_authoritative_tags: None,
    }
}
