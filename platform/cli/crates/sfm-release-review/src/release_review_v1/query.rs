use super::ReleaseReviewDocumentV1;
use super::ReleaseReviewQueryResultV1;
use super::query_context::QueryContext;
use super::query_context::evaluate_expression;
use super::query_parser::QueryParser;
use super::validate_contract_values::require_text;
use super::validate_document::validate;
use crate::review_session_v2::CommentEvaluationV2;
use crate::review_session_v2::evaluate_all;
use eyre::Result;

pub(super) fn validate_named_queries(
    document: &ReleaseReviewDocumentV1,
    evaluations: Vec<CommentEvaluationV2>,
) -> Result<()> {
    for query in &document.named_queries {
        require_text(&query.id, "namedQuery.id")?;
        require_text(&query.expression, "namedQuery.expression")?;
        QueryParser::parse(&query.expression)?;
    }
    let context = QueryContext::new_unchecked(document, evaluations);
    for query in &document.named_queries {
        let parsed = QueryParser::parse(&query.expression)?;
        let mut stack = vec![query.id.to_ascii_lowercase()];
        let _ = evaluate_expression(&context, &parsed, false, &mut stack)?;
    }
    Ok(())
}

/// Evaluate a set expression against the pinned review domain.
///
/// The unwrapped `#approved` atom is deliberately raw; callers request
/// fail-closed approval with `effective(#approved)` or `approved-effective`.
///
/// # Errors
///
/// Returns an error when the document or expression is invalid, a named query
/// cycles, or an atom is unknown.
pub fn query(
    document: &ReleaseReviewDocumentV1,
    expression: &str,
) -> Result<ReleaseReviewQueryResultV1> {
    validate(document)?;
    let parsed = QueryParser::parse(expression)?;
    let evaluations = evaluate_all(&document.review_session)?;
    let context = QueryContext::new_unchecked(document, evaluations);
    let mut stack = Vec::new();
    let review_unit_ids: Vec<String> = evaluate_expression(&context, &parsed, false, &mut stack)?
        .into_iter()
        .collect();
    Ok(ReleaseReviewQueryResultV1 {
        schema: "sfm.release-review-query-result/2".to_owned(),
        expression: expression.to_owned(),
        normalized_expression: parsed.normalized(),
        surface_coverage: context
            .surface_coverage
            .into_iter()
            .filter(|unit| review_unit_ids.contains(&unit.review_unit_id))
            .collect(),
        review_unit_ids,
    })
}

#[cfg(test)]
mod tests {
    use super::super::CompletionStatusV1;
    use super::super::ReleaseReviewDocumentV1;
    use super::super::SnapshotSideV1;
    use super::super::completion;
    use super::super::normalize_query;
    use super::super::query;
    use super::super::test_fixtures::fully_reviewed_document;
    use super::super::test_fixtures::zero_lane_document;
    use super::super::test_support::exact_document;
    use super::super::test_support::in_progress_document;
    use super::super::test_support::promoted_document;

    fn two_lane_document() -> ReleaseReviewDocumentV1 {
        let mut document = exact_document();
        let mut second_lane = document.review_session.revision_lanes[0].clone();
        second_lane.id = "1.20.1".to_owned();
        second_lane.version_label = Some("1.20.1".to_owned());
        second_lane.before.id = "previous_release-1.20.1".to_owned();
        second_lane.after.id = "HEAD-1.20.1".to_owned();
        second_lane.before.documents[0].id = "before-1.20.1:A.java".to_owned();
        second_lane.after.documents[0].id = "after-1.20.1:A.java".to_owned();
        document.review_session.revision_lanes.push(second_lane);

        let mut repository = document.repository_bindings[0].clone();
        repository.lane_id = "1.20.1".to_owned();
        repository.before_commit = "5".repeat(40);
        repository.before_tree = "6".repeat(40);
        repository.candidate_commit = Some("7".repeat(40));
        repository.candidate_tree = Some("8".repeat(40));
        document.repository_bindings.push(repository);

        let mut before_corpus = document
            .corpus_documents
            .iter()
            .find(|corpus| corpus.snapshot_side == SnapshotSideV1::Before)
            .expect("before corpus")
            .clone();
        before_corpus.id = "corpus-before-1.20.1".to_owned();
        before_corpus.lane_id = "1.20.1".to_owned();
        before_corpus.document_revision_id = "before-1.20.1:A.java".to_owned();
        before_corpus.source_locator = "git:5:A.java".to_owned();
        document.corpus_documents.push(before_corpus);

        let mut after_corpus = document
            .corpus_documents
            .iter()
            .find(|corpus| corpus.snapshot_side == SnapshotSideV1::After)
            .expect("after corpus")
            .clone();
        after_corpus.id = "corpus-after-1.20.1".to_owned();
        after_corpus.lane_id = "1.20.1".to_owned();
        after_corpus.document_revision_id = "after-1.20.1:A.java".to_owned();
        after_corpus.source_locator = "git:7:A.java".to_owned();
        document.corpus_documents.push(after_corpus);

        let mut unit = document.review_units[0].clone();
        unit.id = "unit-2".to_owned();
        unit.lane_id = "1.20.1".to_owned();
        unit.before_document_revision_id = Some("before-1.20.1:A.java".to_owned());
        unit.after_document_revision_id = Some("after-1.20.1:A.java".to_owned());
        document.review_units.push(unit);
        document
    }

    #[test]
    fn exact_document_query_preserves_spelling_and_raw_effective_distinction() {
        let expression = "#approved intersect 1.19.2 HEAD";
        let exact = query(&exact_document(), expression).expect("exact query");
        assert_eq!(exact.expression, expression);
        assert_eq!(
            exact.normalized_expression,
            "((#approved intersect 1.19.2) intersect HEAD)"
        );
        assert_eq!(exact.review_unit_ids, ["unit-1"]);

        let promoted = promoted_document();
        let raw = query(&promoted, expression).expect("raw promoted query");
        assert_eq!(raw.review_unit_ids, ["unit-1"]);
        let effective = query(&promoted, "effective(#approved) intersect 1.19.2 HEAD")
            .expect("effective promoted query");
        assert_eq!(effective.review_unit_ids.len(), 0);

        let report = completion(&promoted).expect("promoted completion");
        assert_eq!(report.status, CompletionStatusV1::InProgress);
        assert_eq!(report.approved_raw, 1);
        assert_eq!(report.approved_effective, 0);
        assert_eq!(report.suspended, 1);
        assert_eq!(report.witnesses.changed_domain, ["unit-1"]);
        assert_eq!(report.witnesses.approved_raw, ["unit-1"]);
        assert_eq!(report.witnesses.approved_effective.len(), 0);
        assert_eq!(report.witnesses.remaining, ["unit-1"]);
        assert_eq!(report.witnesses.suspended, ["unit-1"]);
    }

    #[test]
    fn effective_approval_excludes_a_separate_overlapping_blocking_comment() {
        let mut document = exact_document();
        let mut blocking_comment = document.review_session.comments[0].clone();
        blocking_comment.id = "comment-blocking".to_owned();
        blocking_comment.text = "#problem separate overlapping blocker".to_owned();
        document.review_session.comments.push(blocking_comment);

        assert_eq!(
            query(&document, "#approved")
                .expect("raw approval query")
                .review_unit_ids,
            ["unit-1"]
        );
        assert_eq!(
            query(&document, "#problem")
                .expect("raw blocking hashtag query")
                .review_unit_ids,
            ["unit-1"]
        );
        assert_eq!(
            query(&document, "blocking")
                .expect("aggregate blocking query")
                .review_unit_ids,
            ["unit-1"]
        );
        assert!(
            query(&document, "effective(#approved)")
                .expect("effective approval query")
                .review_unit_ids
                .is_empty(),
            "a blocker on a separate overlapping comment must suspend approval"
        );

        let report = completion(&document).expect("blocked completion report");
        assert_eq!(report.status, CompletionStatusV1::InProgress);
        assert_eq!(report.approved_raw, 1);
        assert_eq!(report.approved_effective, 0);
        assert_eq!(report.blocking, 1);
        assert_eq!(report.suspended, 1);
    }

    #[test]
    fn changed_and_uncovered_aliases_and_empty_configured_lanes_are_queryable() {
        let exact = fully_reviewed_document();
        assert_eq!(
            query(&exact, "changed")
                .expect("changed alias")
                .review_unit_ids,
            ["unit-1"]
        );
        assert_eq!(
            query(&exact, "uncovered")
                .expect("covered document has no uncovered units")
                .review_unit_ids
                .len(),
            0
        );

        let in_progress = in_progress_document();
        assert_eq!(
            query(&in_progress, "uncovered")
                .expect("uncovered alias")
                .review_unit_ids,
            ["unit-1"]
        );

        let mut empty_lane = exact;
        empty_lane.review_units.clear();
        empty_lane.resume_state.current_unit_id = None;
        assert_eq!(
            query(&empty_lane, "1.19.2")
                .expect("configured zero-cardinality lane")
                .review_unit_ids
                .len(),
            0
        );
    }

    #[test]
    fn queries_cover_zero_one_and_many_revision_lanes() {
        let zero = zero_lane_document();
        assert_eq!(zero.review_session.revision_lanes.len(), 0);
        assert_eq!(
            query(&zero, "HEAD")
                .expect("zero-lane changed domain")
                .review_unit_ids
                .len(),
            0
        );

        let one = exact_document();
        assert_eq!(one.review_session.revision_lanes.len(), 1);
        assert_eq!(
            query(&one, "1.19.2 HEAD")
                .expect("one-lane query")
                .review_unit_ids,
            ["unit-1"]
        );

        let many = two_lane_document();
        assert_eq!(many.review_session.revision_lanes.len(), 2);
        assert_eq!(
            query(&many, "1.19.2").expect("first lane").review_unit_ids,
            ["unit-1"]
        );
        assert_eq!(
            query(&many, "1.20.1").expect("second lane").review_unit_ids,
            ["unit-2"]
        );
        assert_eq!(
            query(&many, "1.19.2 union 1.20.1")
                .expect("many-lane union")
                .review_unit_ids,
            ["unit-1", "unit-2"]
        );
    }

    #[test]
    fn query_precedence_parentheses_and_unknown_atoms_fail_closed() {
        let document = two_lane_document();

        let implicit_precedence = query(&document, "#approved union remaining intersect 1.20.1")
            .expect("intersection binds more tightly than union");
        assert_eq!(
            implicit_precedence.normalized_expression,
            "(#approved union (remaining intersect 1.20.1))"
        );
        assert_eq!(implicit_precedence.review_unit_ids, ["unit-1", "unit-2"]);

        let grouped = query(&document, "(#approved union remaining) intersect 1.20.1")
            .expect("parentheses override precedence");
        assert_eq!(
            grouped.normalized_expression,
            "((#approved union remaining) intersect 1.20.1)"
        );
        assert_eq!(grouped.review_unit_ids, ["unit-2"]);

        let difference = query(&document, "HEAD difference remaining intersect 1.20.1")
            .expect("intersection binds more tightly than difference");
        assert_eq!(
            difference.normalized_expression,
            "(HEAD difference (remaining intersect 1.20.1))"
        );
        assert_eq!(difference.review_unit_ids, ["unit-1"]);

        let unknown = query(&document, "known-nowhere")
            .expect_err("unknown atoms must fail instead of yielding an empty set");
        assert!(
            unknown
                .to_string()
                .contains("unknown release-review query atom 'known-nowhere'")
        );
        assert!(
            normalize_query("(#approved union remaining")
                .expect_err("unclosed groups must fail")
                .to_string()
                .contains("expected ')' to close query group")
        );
    }
}
