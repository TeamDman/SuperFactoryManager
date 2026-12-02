use super::AddressedRangeV1;
use super::ChangeOperationV1;
use super::CommentSelectorBindingV1;
use super::CorpusDocumentV1;
use super::EvidenceV1;
use super::InvalidationKeyV1;
use super::MaterializationV1;
use super::MigrationDecisionV1;
use super::MigrationReportV1;
use super::NamedQueryV1;
use super::PinnedSelectionRangeV1;
use super::PinnedSelectionV1;
use super::ProducerGenerationV1;
use super::ProposalConfidenceV1;
use super::ReleaseReviewDocumentV1;
use super::RepositoryBindingV1;
use super::ResumeStateV1;
use super::ReviewUnitV1;
use super::SCHEMA;
use super::SelectionDirectionV1;
use super::SelectorEvaluationResultV1;
use super::SelectorEvaluationStatusV1;
use super::SelectorKindV1;
use super::SelectorProposalV1;
use super::SnapshotSideV1;
use super::SurfaceKindV1;
use super::Utf8RangeV1;
use crate::review_session_v1::COORDINATE_SYSTEM;
use crate::review_session_v1::CommentStyleRuleV1;
use crate::review_session_v1::CompletionPolicyV1;
use crate::review_session_v1::DocumentRevisionV1;
use crate::review_session_v1::ProvenanceV1;
use crate::review_session_v1::RepositoryV1;
use crate::review_session_v1::RevisionLaneV1;
use crate::review_session_v1::SelectionRuleV1;
use crate::review_session_v1::SnapshotV1;
use crate::review_session_v1::sha256;
use crate::review_session_v2::CandidatePromotionLinkV2;
use crate::review_session_v2::CommentTargetV2;
use crate::review_session_v2::CommentV2;
use crate::review_session_v2::ReviewSessionV2;
use crate::review_session_v2::SCHEMA as SESSION_SCHEMA;

#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "One full review document keeps the fixture relationships visible."
)]
pub fn exact_document() -> ReleaseReviewDocumentV1 {
    let before_text = "class A { int oldValue; }\n";
    let after_text = "class A { int value; }\n";
    let before_sha = sha256(before_text.as_bytes());
    let after_sha = sha256(after_text.as_bytes());
    let selection = PinnedSelectionV1 {
        selection_revision: "selection/1".to_owned(),
        source_expression: "editor://focused".to_owned(),
        primary_range_index: 0,
        ranges: vec![PinnedSelectionRangeV1 {
            direction: SelectionDirectionV1::Forward,
            document_revision_id: "after:A.java".to_owned(),
            document_sha256: after_sha.clone(),
            start_byte: 0,
            end_byte: after_text.len(),
        }],
    };
    let rule = SelectionRuleV1::LiteralUtf8Range {
        document_revision_id: "after:A.java".to_owned(),
        start_byte: 0,
        end_byte: after_text.len(),
        document_sha256: after_sha.clone(),
        selected_text_sha256: after_sha.clone(),
    };
    let proposal = SelectorProposalV1 {
        id: "selector-1".to_owned(),
        kind: SelectorKindV1::Declaration,
        selection_rule: rule.clone(),
        literal_witness: selection.clone(),
        semantic_provider: Some("sfm.java-interaction-map".to_owned()),
        semantic_key: Some("A".to_owned()),
        semantic_provenance: vec![
            EvidenceV1 {
                key: "provider".to_owned(),
                value: "java".to_owned(),
            },
            EvidenceV1 {
                key: "generation".to_owned(),
                value: "1".to_owned(),
            },
        ],
        confidence: ProposalConfidenceV1::Exact,
        projection_fingerprint: "3".repeat(64),
        source_snapshot_id: "after".to_owned(),
        diagnostics: Vec::new(),
    };
    let evaluation = SelectorEvaluationResultV1 {
        selector_id: "selector-1".to_owned(),
        status: SelectorEvaluationStatusV1::Exact,
        ranges: vec![AddressedRangeV1 {
            document_revision_id: "after:A.java".to_owned(),
            start_byte: 0,
            end_byte: after_text.len(),
        }],
        candidates: Vec::new(),
        invalidation_keys: vec![InvalidationKeyV1 {
            owner: "java".to_owned(),
            generation: "1".to_owned(),
            fingerprint: "4".repeat(64),
        }],
        diagnostics: Vec::new(),
    };
    ReleaseReviewDocumentV1 {
        schema: SCHEMA.to_owned(),
        review_session: ReviewSessionV2 {
            schema: SESSION_SCHEMA.to_owned(),
            id: "release-review".to_owned(),
            title: "1.19.2 release review".to_owned(),
            coordinate_system: COORDINATE_SYSTEM.to_owned(),
            revision_lanes: vec![RevisionLaneV1 {
                id: "1.19.2".to_owned(),
                repository: RepositoryV1 {
                    id: "sfm".to_owned(),
                    root_hint: ".".to_owned(),
                },
                version_label: Some("1.19.2".to_owned()),
                before: SnapshotV1 {
                    id: "previous_release".to_owned(),
                    documents: vec![DocumentRevisionV1 {
                        id: "before:A.java".to_owned(),
                        path: "A.java".to_owned(),
                        encoding: "utf-8".to_owned(),
                        sha256: before_sha.clone(),
                        text: before_text.to_owned(),
                    }],
                },
                after: SnapshotV1 {
                    id: "HEAD".to_owned(),
                    documents: vec![DocumentRevisionV1 {
                        id: "after:A.java".to_owned(),
                        path: "A.java".to_owned(),
                        encoding: "utf-8".to_owned(),
                        sha256: after_sha.clone(),
                        text: after_text.to_owned(),
                    }],
                },
            }],
            comments: vec![CommentV2 {
                id: "comment-1".to_owned(),
                text: "#approved reviewed".to_owned(),
                provenance: ProvenanceV1 {
                    kind: "human".to_owned(),
                    producer: "maintainer".to_owned(),
                    version: "1".to_owned(),
                    parent_comment_ids: Vec::new(),
                },
                target: CommentTargetV2::CommittedSelection {
                    selection_rule: rule,
                    candidate_promotion: None,
                },
                forbidden_authoritative_tags: None,
            }],
            style_rules: vec![CommentStyleRuleV1 {
                id: "approved".to_owned(),
                required_hashtags: vec!["#approved".to_owned()],
                priority: 10,
                foreground: Some("green".to_owned()),
                background: None,
                underline: None,
                gutter_marker: Some("A".to_owned()),
                enabled: true,
            }],
            completion_policy: CompletionPolicyV1 {
                coverage_mode: "changed_surface".to_owned(),
                approval_hashtag: "#approved".to_owned(),
                blocking_hashtags: vec!["#problem".to_owned(), "#needs-change".to_owned()],
            },
        },
        repository_bindings: vec![RepositoryBindingV1 {
            lane_id: "1.19.2".to_owned(),
            repository_id: "sfm".to_owned(),
            root_hint: ".".to_owned(),
            before_label: "4.34.0-1.19.2".to_owned(),
            before_commit: "1".repeat(40),
            before_tree: "2".repeat(40),
            after_label: "HEAD".to_owned(),
            candidate_commit: Some("3".repeat(40)),
            candidate_tree: Some("4".repeat(40)),
            working_tree_capture: None,
            review_evidence_paths: vec!["docs/reviews/release.sfm-review.json".to_owned()],
        }],
        corpus_documents: vec![
            CorpusDocumentV1 {
                id: "corpus-before".to_owned(),
                lane_id: "1.19.2".to_owned(),
                snapshot_side: SnapshotSideV1::Before,
                path: "A.java".to_owned(),
                document_revision_id: "before:A.java".to_owned(),
                sha256: before_sha,
                source_owner: "git:before".to_owned(),
                source_locator: "git:1:A.java".to_owned(),
                materialization: MaterializationV1::Complete,
            },
            CorpusDocumentV1 {
                id: "corpus-after".to_owned(),
                lane_id: "1.19.2".to_owned(),
                snapshot_side: SnapshotSideV1::After,
                path: "A.java".to_owned(),
                document_revision_id: "after:A.java".to_owned(),
                sha256: after_sha,
                source_owner: "git:after".to_owned(),
                source_locator: "git:3:A.java".to_owned(),
                materialization: MaterializationV1::Complete,
            },
        ],
        review_units: vec![ReviewUnitV1 {
            id: "unit-1".to_owned(),
            lane_id: "1.19.2".to_owned(),
            operation: ChangeOperationV1::Modified,
            path_before: Some("A.java".to_owned()),
            path_after: Some("A.java".to_owned()),
            before_document_revision_id: Some("before:A.java".to_owned()),
            after_document_revision_id: Some("after:A.java".to_owned()),
            before_ranges: vec![Utf8RangeV1 {
                start_byte: 0,
                end_byte: before_text.len(),
            }],
            after_ranges: vec![Utf8RangeV1 {
                start_byte: 0,
                end_byte: after_text.len(),
            }],
            language: "java".to_owned(),
            surface_kind: SurfaceKindV1::Declaration,
            semantic_key: Some("A".to_owned()),
            limitation: None,
            producer_id: "git-java".to_owned(),
            producer_generation: "1".to_owned(),
        }],
        selector_bindings: vec![CommentSelectorBindingV1 {
            comment_id: "comment-1".to_owned(),
            captured_selection: selection,
            selected_proposal: proposal,
        }],
        migration_reports: vec![MigrationReportV1 {
            id: "migration-1".to_owned(),
            source_selector_id: "selector-1".to_owned(),
            source_evaluation: evaluation.clone(),
            candidate_evaluation: evaluation,
            old_witnesses: Vec::new(),
            new_candidates: Vec::new(),
            decision: MigrationDecisionV1::Unresolved,
            decision_comment_id: None,
        }],
        named_queries: vec![NamedQueryV1 {
            id: "reviewable".to_owned(),
            expression: "#approved intersect 1.19.2 HEAD".to_owned(),
        }],
        resume_state: ResumeStateV1 {
            active_query_id: Some("reviewable".to_owned()),
            active_query_expression: None,
            current_unit_id: Some("unit-1".to_owned()),
            deferred_unit_ids: Vec::new(),
            generation: 1,
        },
        producer_generations: vec![ProducerGenerationV1 {
            producer_id: "git-java".to_owned(),
            generation: "1".to_owned(),
            input_fingerprint: "1".repeat(64),
            output_fingerprint: "2".repeat(64),
        }],
        completion_attestations: Vec::new(),
    }
}

#[must_use]
/// # Panics
/// Panics if the canonical fixture no longer uses a committed selection.
pub fn promoted_document() -> ReleaseReviewDocumentV1 {
    let mut document = exact_document();
    let CommentTargetV2::CommittedSelection {
        candidate_promotion,
        ..
    } = &mut document.review_session.comments[0].target
    else {
        panic!("committed target expected");
    };
    *candidate_promotion = Some(CandidatePromotionLinkV2 {
        source_candidate_comment_id: "candidate-comment".to_owned(),
        source_candidate_target_sha256: "5".repeat(64),
        decision_id: "decision".to_owned(),
        executed_history_head_id: "history".to_owned(),
        executed_state_id: "state".to_owned(),
        executed_state_hash: "state-hash".to_owned(),
        correspondence: "exact".to_owned(),
        correspondence_evidence: Vec::new(),
    });
    document
}

#[must_use]
pub fn fully_reviewed_document() -> ReleaseReviewDocumentV1 {
    let mut document = exact_document();
    let before = document.review_session.revision_lanes[0].before.documents[0].clone();
    let mut approval = document.review_session.comments[0].clone();
    "test:approved-before".clone_into(&mut approval.id);
    approval.target = CommentTargetV2::CommittedSelection {
        selection_rule: SelectionRuleV1::LiteralUtf8Range {
            document_revision_id: before.id,
            start_byte: 0,
            end_byte: before.text.len(),
            document_sha256: before.sha256.clone(),
            selected_text_sha256: before.sha256,
        },
        candidate_promotion: None,
    };
    document.review_session.comments.push(approval);
    document
}

#[must_use]
pub fn in_progress_document() -> ReleaseReviewDocumentV1 {
    let mut document = exact_document();
    "review pending".clone_into(&mut document.review_session.comments[0].text);
    document
}

#[must_use]
pub fn stale_document() -> ReleaseReviewDocumentV1 {
    let mut document = exact_document();
    "2".clone_into(&mut document.review_units[0].producer_generation);
    document
}
