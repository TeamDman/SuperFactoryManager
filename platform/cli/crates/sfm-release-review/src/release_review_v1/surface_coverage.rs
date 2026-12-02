use super::MaterializationV1;
use super::ReleaseReviewDocumentV1;
use super::UnitSurfaceCoverage;
use crate::review_session_v1::DocumentRangeV1;
use crate::review_session_v1::difference;
use crate::review_session_v1::intersection;
use crate::review_session_v1::normalize;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

pub(super) fn surface_coverage(
    document: &ReleaseReviewDocumentV1,
    approvals: &[DocumentRangeV1],
    blockers: &[DocumentRangeV1],
) -> Vec<UnitSurfaceCoverage> {
    let sources = document
        .review_session
        .revision_lanes
        .iter()
        .flat_map(|lane| lane.before.documents.iter().chain(&lane.after.documents))
        .map(|source| (source.id.as_str(), source))
        .collect::<BTreeMap<_, _>>();
    let corpus = document
        .corpus_documents
        .iter()
        .map(|source| (source.document_revision_id.as_str(), source))
        .collect::<BTreeMap<_, _>>();
    let mut approved_by_revision = BTreeMap::<String, Vec<DocumentRangeV1>>::new();
    for range in difference(approvals, blockers) {
        approved_by_revision
            .entry(range.document_revision_id.clone())
            .or_default()
            .push(range);
    }
    let mut result = Vec::new();
    for unit in &document.review_units {
        let mut required = Vec::new();
        let mut bounded = true;
        for (revision, ranges) in [
            (&unit.before_document_revision_id, &unit.before_ranges),
            (&unit.after_document_revision_id, &unit.after_ranges),
        ] {
            let Some(id) = revision.as_deref() else {
                bounded &= ranges.is_empty();
                continue;
            };
            let Some(source) = sources.get(id) else {
                bounded = false;
                continue;
            };
            if corpus
                .get(id)
                .is_none_or(|entry| entry.materialization != MaterializationV1::Complete)
            {
                bounded = false;
                continue;
            }
            let text = &source.text;
            if ranges.is_empty() {
                if text.is_empty() {
                    bounded = false;
                } else {
                    required.push(DocumentRangeV1 {
                        document_revision_id: id.to_owned(),
                        start_byte: 0,
                        end_byte: text.len(),
                    });
                }
            } else {
                for range in ranges {
                    if range.end_byte < range.start_byte
                        || !text.is_char_boundary(range.start_byte)
                        || !text.is_char_boundary(range.end_byte)
                    {
                        bounded = false;
                    } else if range.start_byte < range.end_byte {
                        required.push(DocumentRangeV1 {
                            document_revision_id: id.to_owned(),
                            start_byte: range.start_byte,
                            end_byte: range.end_byte,
                        });
                    }
                }
            }
        }
        let required = normalize(required);
        let revisions = required
            .iter()
            .map(|range| range.document_revision_id.as_str())
            .collect::<BTreeSet<_>>();
        let applicable = revisions
            .iter()
            .filter_map(|id| approved_by_revision.get(*id))
            .flatten()
            .cloned()
            .collect::<Vec<_>>();
        result.push(UnitSurfaceCoverage {
            review_unit_id: unit.id.clone(),
            bounded: bounded && !required.is_empty(),
            approved: intersection(&required, &applicable),
            remaining: difference(&required, &applicable),
            required,
        });
    }
    result.sort_by(|left, right| left.review_unit_id.cmp(&right.review_unit_id));
    result
}

#[cfg(test)]
mod tests {
    use super::super::completion;
    use super::super::parse;
    use super::super::query;
    use super::super::test_fixtures::JAVA_CANONICAL_FIXTURE;
    use super::super::test_fixtures::literal_comment;
    use crate::review_session_v1::DocumentRangeV1;

    #[test]
    fn one_byte_approval_leaves_the_rest_of_the_unit_unreviewed() {
        let mut document = parse(JAVA_CANONICAL_FIXTURE).expect("fixture");
        let after = document.review_session.revision_lanes[0].after.documents[0].clone();
        let partial = literal_comment(
            &after,
            "human:approved-value",
            "#approved One test byte",
            35,
            36,
            None,
        );
        *document
            .review_session
            .comments
            .iter_mut()
            .find(|comment| comment.id == "human:approved-value")
            .expect("approval") = partial;
        assert_eq!(
            query(&document, "#approved").unwrap().review_unit_ids,
            ["unit:src/Cafe.java:value"]
        );
        assert_eq!(
            query(&document, "effective(#approved)")
                .unwrap()
                .review_unit_ids
                .len(),
            0
        );
        let report = completion(&document).unwrap();
        let surface = report
            .surface_coverage
            .iter()
            .find(|unit| unit.review_unit_id == "unit:src/Cafe.java:value")
            .unwrap();
        assert_eq!(
            surface.remaining,
            vec![
                DocumentRangeV1 {
                    document_revision_id: after.id.clone(),
                    start_byte: 36,
                    end_byte: 60
                },
                DocumentRangeV1 {
                    document_revision_id: "1.19.2:before:src/Cafe.java".to_owned(),
                    start_byte: 35,
                    end_byte: 60
                },
            ]
        );
        assert_eq!(
            report.suspended, 0,
            "Partial exact approval is not suspended"
        );
    }

    #[test]
    fn overlapping_approvals_union_without_filling_a_one_byte_gap() {
        let mut document = parse(JAVA_CANONICAL_FIXTURE).expect("fixture");
        document
            .review_session
            .comments
            .iter_mut()
            .find(|comment| comment.id == "human:approved-value")
            .unwrap()
            .text = "Test note".to_owned();
        let before = document.review_session.revision_lanes[0].before.documents[0].clone();
        let after = document.review_session.revision_lanes[0].after.documents[0].clone();
        for (index, (source, start, end)) in [
            (&before, 35, 60),
            (&after, 35, 45),
            (&after, 40, 45),
            (&after, 46, 60),
        ]
        .into_iter()
        .enumerate()
        {
            document.review_session.comments.push(literal_comment(
                source,
                &format!("test:approval:{index}"),
                "#approved Test fragment",
                start,
                end,
                None,
            ));
        }
        let report = completion(&document).unwrap();
        let surface = report
            .surface_coverage
            .iter()
            .find(|unit| unit.review_unit_id == "unit:src/Cafe.java:value")
            .unwrap();
        assert_eq!(
            surface.remaining,
            vec![DocumentRangeV1 {
                document_revision_id: after.id.clone(),
                start_byte: 45,
                end_byte: 46
            }]
        );
        assert_eq!(
            surface
                .approved
                .iter()
                .map(|range| range.end_byte - range.start_byte)
                .sum::<usize>(),
            49
        );
        document.review_session.comments.push(literal_comment(
            &after,
            "test:gap",
            "#approved Test gap",
            45,
            46,
            None,
        ));
        assert_eq!(
            query(&document, "effective(#approved)")
                .unwrap()
                .review_unit_ids,
            ["unit:src/Cafe.java:value"]
        );
        assert_eq!(
            query(&document, "remaining").unwrap().review_unit_ids,
            ["unit:src/Other.java:file"]
        );
    }
}
