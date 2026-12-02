use crate::review_session_v1::DocumentRangeV1;
use crate::review_session_v1::SelectionRuleV1;
use crate::review_session_v2::CommentTargetV2;

pub(super) fn original_ranges(target: &CommentTargetV2) -> Vec<DocumentRangeV1> {
    let CommentTargetV2::CommittedSelection { selection_rule, .. } = target else {
        return Vec::new();
    };
    let mut answer = Vec::new();
    literal_ranges(selection_rule, &mut answer);
    answer
}

fn literal_ranges(rule: &SelectionRuleV1, answer: &mut Vec<DocumentRangeV1>) {
    match rule {
        SelectionRuleV1::LiteralUtf8Range {
            document_revision_id,
            start_byte,
            end_byte,
            ..
        } => answer.push(DocumentRangeV1 {
            document_revision_id: document_revision_id.clone(),
            start_byte: *start_byte,
            end_byte: *end_byte,
        }),
        SelectionRuleV1::Union { rules } | SelectionRuleV1::Intersection { rules } => {
            for rule in rules {
                literal_ranges(rule, answer);
            }
        }
        SelectionRuleV1::Difference { include, exclude } => {
            literal_ranges(include, answer);
            for rule in exclude {
                literal_ranges(rule, answer);
            }
        }
    }
}
