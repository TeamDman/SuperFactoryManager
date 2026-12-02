use super::OBSERVATION_SCHEMA;
use super::ReleaseReviewDocumentV1;
use super::ResumeStateV1;
use super::WORKING_TREE_SCHEMA;
use super::to_canonical_json;
use crate::review_session_v1::sha256;
use eyre::Result;

pub const HASH_DOMAIN: &str = "sfm.release-review/1:semantic-state:exact-coverage/2\n";

pub const WORKING_TREE_HASH_DOMAIN: &str = "sfm.release-review/2:semantic-state:exact-coverage/2\n";

/// Compute SHA-256 over the canonical semantic projection. Resume state and
/// attestations are replaced before serialization so the hash is non-circular.
///
/// # Errors
///
/// Returns an error when the semantic projection is invalid or cannot be
/// serialized.
pub fn semantic_state_hash(document: &ReleaseReviewDocumentV1) -> Result<String> {
    let mut projection = document.clone();
    projection.resume_state = ResumeStateV1::empty();
    projection.completion_attestations.clear();
    projection.review_session.style_rules.clear();
    let canonical = to_canonical_json(&projection)?;
    let domain = if document.schema == OBSERVATION_SCHEMA {
        "sfm.release-review-observation/3:semantic-state:exact-coverage/2\n"
    } else if document.schema == WORKING_TREE_SCHEMA {
        WORKING_TREE_HASH_DOMAIN
    } else {
        HASH_DOMAIN
    };
    Ok(sha256(format!("{domain}{canonical}").as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::super::CompletionAttestationV1;
    use super::super::semantic_state_hash;
    use super::super::test_support::exact_document;
    use crate::review_session_v1::SelectionRuleV1;
    use crate::review_session_v1::sha256;
    use crate::review_session_v2::CommentTargetV2;

    #[test]
    fn target_only_and_named_query_changes_invalidate_semantic_state() {
        let mut document = exact_document();
        document.selector_bindings.clear();
        document.migration_reports.clear();
        let baseline = semantic_state_hash(&document).expect("baseline semantic state");

        let mut target_changed = document.clone();
        let after = &target_changed.review_session.revision_lanes[0]
            .after
            .documents[0];
        target_changed.review_session.comments[0].target = CommentTargetV2::CommittedSelection {
            selection_rule: SelectionRuleV1::LiteralUtf8Range {
                document_revision_id: after.id.clone(),
                start_byte: 0,
                end_byte: 5,
                document_sha256: after.sha256.clone(),
                selected_text_sha256: sha256(&after.text.as_bytes()[0..5]),
            },
            candidate_promotion: None,
        };
        assert_ne!(
            semantic_state_hash(&target_changed).expect("target-dependent hash"),
            baseline
        );

        let mut query_changed = document.clone();
        query_changed.named_queries[0].expression = "remaining intersect 1.19.2 HEAD".to_owned();
        assert_ne!(
            semantic_state_hash(&query_changed).expect("query-dependent hash"),
            baseline
        );

        let mut policy_changed = document;
        policy_changed
            .review_session
            .completion_policy
            .blocking_hashtags
            .push("#security".to_owned());
        assert_ne!(
            semantic_state_hash(&policy_changed).expect("policy-dependent hash"),
            baseline
        );
    }

    #[test]
    fn semantic_hash_is_non_circular_and_covers_semantic_inputs() {
        let document = exact_document();
        let baseline = semantic_state_hash(&document).expect("baseline semantic hash");

        let mut navigated = document.clone();
        navigated.resume_state.generation += 1;
        navigated.resume_state.current_unit_id = None;
        assert_eq!(
            semantic_state_hash(&navigated).expect("resume-independent hash"),
            baseline
        );

        let mut attested = document.clone();
        attested
            .completion_attestations
            .push(CompletionAttestationV1 {
                id: "attestation-1".to_owned(),
                review_semantic_state_hash: baseline.clone(),
                maintainer: "maintainer".to_owned(),
                attested_at: "2026-08-23T00:00:00-04:00".to_owned(),
                statement: "I reviewed the pinned release domain.".to_owned(),
            });
        assert_eq!(
            semantic_state_hash(&attested).expect("attestation-independent hash"),
            baseline
        );

        let mut presentation_changed = document.clone();
        presentation_changed.review_session.style_rules.clear();
        assert_eq!(
            semantic_state_hash(&presentation_changed).expect("presentation-independent hash"),
            baseline
        );

        let mut comment_changed = document.clone();
        comment_changed.review_session.comments[0]
            .text
            .push_str(" again");
        assert_ne!(
            semantic_state_hash(&comment_changed).expect("comment-dependent hash"),
            baseline
        );

        let mut policy_changed = document.clone();
        policy_changed
            .review_session
            .completion_policy
            .blocking_hashtags
            .push("#security".to_owned());
        assert_ne!(
            semantic_state_hash(&policy_changed).expect("policy-dependent hash"),
            baseline
        );

        let mut producer_changed = document.clone();
        producer_changed.producer_generations[0].input_fingerprint = "9".repeat(64);
        assert_ne!(
            semantic_state_hash(&producer_changed).expect("producer-dependent hash"),
            baseline
        );

        let mut corpus_changed = document;
        corpus_changed.corpus_documents[0].source_locator = "git:other:A.java".to_owned();
        assert_ne!(
            semantic_state_hash(&corpus_changed).expect("corpus-dependent hash"),
            baseline
        );
    }
}
