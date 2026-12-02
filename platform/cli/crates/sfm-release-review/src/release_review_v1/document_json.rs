use super::ReleaseReviewDocumentV1;
use super::canonicalize_document::canonicalize;
use super::validate_document::validate;
use super::validate_tagged_contract_json;
use eyre::Result;
use eyre::WrapErr as _;
use eyre::eyre;
use facet_json::from_str;
use facet_json::to_string_pretty;

/// Parse, canonicalize, and validate a portable release-review document.
///
/// # Errors
///
/// Returns an error for unknown fields, unsupported discriminators, dangling
/// identities, malformed queries, or violated contract invariants.
pub fn parse(input: &str) -> Result<ReleaseReviewDocumentV1> {
    validate_tagged_contract_json(input)?;
    let mut document: ReleaseReviewDocumentV1 =
        from_str(input).map_err(|error| eyre!("invalid release-review v1 JSON: {error:?}"))?;
    canonicalize(&mut document)?;
    validate(&document)?;
    Ok(document)
}

/// Serialize a validated document with the canonical Java/Rust field order.
///
/// # Errors
///
/// Returns an error when canonicalization, validation, or serialization fails.
pub fn to_canonical_json(document: &ReleaseReviewDocumentV1) -> Result<String> {
    let mut canonical = document.clone();
    canonicalize(&mut canonical)?;
    validate(&canonical)?;
    let mut output =
        to_string_pretty(&canonical).wrap_err("could not serialize release-review v1")?;
    output.push('\n');
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::super::MaterializationV1;
    use super::super::ReleaseReviewDocumentV1;
    use super::super::SelectorKindV1;
    use super::super::parse;
    use super::super::query;
    use super::super::test_fixtures::JAVA_CANONICAL_FIXTURE;
    use super::super::test_support::exact_document;
    use super::super::to_canonical_json;
    use super::super::validate_document::validate;
    use crate::review_session_v1::SelectionRuleV1;
    use crate::review_session_v1::derived_hashtags;
    use crate::review_session_v2::CommentTargetV2;
    use std::collections::BTreeSet;

    #[test]
    fn rust_parser_and_writer_preserve_the_java_canonical_fixture_bytes() {
        let parsed = parse(JAVA_CANONICAL_FIXTURE).expect("Java canonical fixture should parse");
        assert_eq!(
            to_canonical_json(&parsed).expect("Rust canonical fixture emission"),
            JAVA_CANONICAL_FIXTURE.replace("\r\n", "\n")
        );
    }

    #[test]
    fn shared_fixture_freezes_three_snapshots_multidocument_unicode_and_one_approval_authority() {
        let parsed = parse(JAVA_CANONICAL_FIXTURE).expect("shared canonical fixture should parse");
        let pinned_lane = parsed
            .review_session
            .revision_lanes
            .iter()
            .find(|lane| lane.id == "1.19.2")
            .expect("pinned release lane");
        let live_lane = parsed
            .review_session
            .revision_lanes
            .iter()
            .find(|lane| lane.id == "1.19.2-live")
            .expect("current-live witness lane");
        assert_eq!(
            pinned_lane.before.id,
            "1111111111111111111111111111111111111111"
        );
        assert_eq!(
            pinned_lane.after.id,
            "2222222222222222222222222222222222222222"
        );
        assert_eq!(pinned_lane.after.id, live_lane.before.id);
        assert_eq!(
            live_lane.after.id,
            "5555555555555555555555555555555555555555"
        );
        assert_eq!(
            pinned_lane
                .after
                .documents
                .iter()
                .map(|document| document.path.as_str())
                .collect::<Vec<_>>(),
            ["src/Cafe.java", "src/Other.java", "src/Unicode.java"]
        );

        let pinned_repository = parsed
            .repository_bindings
            .iter()
            .find(|binding| binding.lane_id == "1.19.2")
            .expect("pinned repository binding");
        let live_repository = parsed
            .repository_bindings
            .iter()
            .find(|binding| binding.lane_id == "1.19.2-live")
            .expect("live repository binding");
        assert_eq!(
            pinned_repository.git_candidate().unwrap(),
            pinned_lane.after.id
        );
        assert_eq!(
            live_repository.before_commit,
            pinned_repository.git_candidate().unwrap()
        );
        assert_eq!(live_repository.git_candidate().unwrap(), live_lane.after.id);
        assert_ne!(
            pinned_repository.candidate_commit,
            live_repository.candidate_commit
        );

        assert_shared_fixture_unicode_binding(&parsed, pinned_repository.git_candidate().unwrap());
        assert_shared_fixture_corpus_and_approvals(&parsed);
    }

    fn assert_shared_fixture_unicode_binding(
        parsed: &ReleaseReviewDocumentV1,
        pinned_commit: &str,
    ) {
        let binding = parsed
            .selector_bindings
            .iter()
            .find(|binding| binding.comment_id == "human:unicode-multidoc-note")
            .expect("multi-document Unicode selector binding");
        assert_eq!(binding.captured_selection.primary_range_index, 1);
        assert_eq!(
            binding.captured_selection.selection_revision,
            "selection-fixture@2222222222222222222222222222222222222222"
        );
        assert!(
            !binding
                .captured_selection
                .selection_revision
                .contains("5555555555555555555555555555555555555555")
        );
        assert_eq!(
            binding
                .captured_selection
                .ranges
                .iter()
                .map(|range| format!(
                    "{}:{}-{}:{:?}",
                    range.document_revision_id, range.start_byte, range.end_byte, range.direction
                ))
                .collect::<Vec<_>>(),
            [
                "1.19.2:after:src/Cafe.java:23-28:Backward",
                "1.19.2:after:src/Unicode.java:61-67:Forward",
                "1.19.2:after:src/Unicode.java:23-30:Forward",
            ]
        );
        assert_eq!(
            binding.captured_selection,
            binding.selected_proposal.literal_witness
        );
        assert_eq!(
            binding.selected_proposal.kind,
            SelectorKindV1::BoundedMultiRegion
        );
        assert_eq!(binding.selected_proposal.source_snapshot_id, pinned_commit);
        assert_eq!(
            binding
                .selected_proposal
                .semantic_provenance
                .iter()
                .map(|evidence| (evidence.key.as_str(), evidence.value.as_str()))
                .collect::<Vec<_>>(),
            [
                (
                    "current-live-revision",
                    "5555555555555555555555555555555555555555"
                ),
                (
                    "pinned-review-revision",
                    "2222222222222222222222222222222222222222"
                ),
                ("region-kind", "disjoint-multi-document-unicode"),
            ]
        );
        let SelectionRuleV1::Union { rules } = &binding.selected_proposal.selection_rule else {
            panic!("multi-document selector must remain an ordered union");
        };
        assert_eq!(rules.len(), 3);
        let comment = parsed
            .review_session
            .comments
            .iter()
            .find(|comment| comment.id == binding.comment_id)
            .expect("selector owner comment");
        let CommentTargetV2::CommittedSelection {
            selection_rule,
            candidate_promotion,
        } = &comment.target
        else {
            panic!("fixture selector owner must be a committed comment");
        };
        assert_eq!(selection_rule, &binding.selected_proposal.selection_rule);
        assert!(candidate_promotion.is_none());
    }

    fn assert_shared_fixture_corpus_and_approvals(parsed: &ReleaseReviewDocumentV1) {
        assert_eq!(
            parsed
                .corpus_documents
                .iter()
                .map(|document| format!(
                    "{}|{}|{}|{:?}",
                    document.id,
                    document.source_owner,
                    document.source_locator,
                    document.materialization
                ))
                .collect::<Vec<_>>(),
            [
                "corpus:before:cafe|git|1111111111111111111111111111111111111111:src/Cafe.java|Complete",
                "corpus:after:cafe|git|2222222222222222222222222222222222222222:src/Cafe.java|Complete",
                "corpus:after:other|git|2222222222222222222222222222222222222222:src/Other.java|Complete",
                "corpus:after:unicode|git|2222222222222222222222222222222222222222:src/Unicode.java|Complete",
                "corpus:live-before:cafe|git|2222222222222222222222222222222222222222:src/Cafe.java|Complete",
                "corpus:live-after:cafe|git|5555555555555555555555555555555555555555:src/Cafe.java|Complete",
                "corpus:live-after:missing|candidate-history-frame|fixture-plan#live:src/Missing.java|Missing",
                "corpus:live-after:partial|candidate-history-frame|fixture-plan#live:src/Partial.java|Partial",
            ]
        );
        let complete = parsed
            .corpus_documents
            .iter()
            .find(|document| document.id == "corpus:after:cafe")
            .expect("complete corpus witness");
        assert_eq!(complete.source_owner, "git");
        assert_eq!(
            complete.source_locator,
            "2222222222222222222222222222222222222222:src/Cafe.java"
        );
        assert_eq!(complete.materialization, MaterializationV1::Complete);
        let partial = parsed
            .corpus_documents
            .iter()
            .find(|document| document.id == "corpus:live-after:partial")
            .expect("partial frame witness");
        assert_eq!(partial.materialization, MaterializationV1::Partial);
        assert_eq!(partial.source_owner, "candidate-history-frame");
        assert_eq!(partial.source_locator, "fixture-plan#live:src/Partial.java");
        let missing = parsed
            .corpus_documents
            .iter()
            .find(|document| document.id == "corpus:live-after:missing")
            .expect("missing frame witness");
        assert_eq!(missing.materialization, MaterializationV1::Missing);
        assert_eq!(missing.source_owner, "candidate-history-frame");
        assert_eq!(missing.source_locator, "fixture-plan#live:src/Missing.java");

        let embedded_ids = parsed
            .review_session
            .revision_lanes
            .iter()
            .flat_map(|lane| lane.before.documents.iter().chain(&lane.after.documents))
            .map(|document| document.id.as_str())
            .collect::<BTreeSet<_>>();
        assert!(!embedded_ids.contains(partial.document_revision_id.as_str()));
        assert!(!embedded_ids.contains(missing.document_revision_id.as_str()));

        let approval_comments = parsed
            .review_session
            .comments
            .iter()
            .filter(|comment| {
                derived_hashtags(&comment.text)
                    .iter()
                    .any(|hashtag| hashtag == "#approved")
            })
            .map(|comment| comment.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(approval_comments, ["human:approved-value"]);
        assert_eq!(JAVA_CANONICAL_FIXTURE.matches("\"comments\":").count(), 1);
        assert_eq!(JAVA_CANONICAL_FIXTURE.matches("\"approved\":").count(), 0);
        assert_eq!(
            query(parsed, "#approved intersect 1.19.2 HEAD")
                .expect("raw approval query")
                .review_unit_ids,
            ["unit:src/Cafe.java:value"]
        );

        let mut corpus_hash_mismatch = parsed.clone();
        corpus_hash_mismatch
            .corpus_documents
            .iter_mut()
            .find(|document| document.id == "corpus:after:cafe")
            .expect("mutable corpus witness")
            .sha256 = "0".repeat(64);
        assert!(validate(&corpus_hash_mismatch).is_err());
    }

    #[test]
    fn canonical_document_round_trips_and_rejects_unknown_fields() {
        let document = exact_document();
        let canonical = to_canonical_json(&document).expect("canonical release review");
        let reparsed = parse(&canonical).expect("canonical release review should parse");
        assert_eq!(
            to_canonical_json(&reparsed).expect("canonical re-emission"),
            canonical
        );

        let root_unknown = canonical.replacen('{', "{\"future_root\":true,", 1);
        assert!(parse(&root_unknown).is_err(), "root fields must be strict");

        let nested_unknown = canonical.replacen(
            "\"text\": \"#approved reviewed\",",
            "\"text\": \"#approved reviewed\",\n      \"future_comment\": true,",
            1,
        );
        assert_ne!(nested_unknown, canonical, "nested fixture edit must apply");
        assert!(
            parse(&nested_unknown).is_err(),
            "nested contract fields must be strict"
        );

        let rule_unknown = canonical.replacen(
            "\"kind\": \"literal_utf8_range\",",
            "\"kind\": \"literal_utf8_range\",\n            \"future_rule_field\": true,",
            1,
        );
        assert_ne!(
            rule_unknown, canonical,
            "selection-rule fixture edit must apply"
        );
        assert!(
            parse(&rule_unknown).is_err(),
            "tagged selection-rule fields must be strict"
        );
    }
}
