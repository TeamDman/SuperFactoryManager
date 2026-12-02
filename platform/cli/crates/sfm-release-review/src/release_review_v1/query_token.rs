use super::query_token_kind::QueryTokenKind;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct QueryToken {
    pub(super) kind: QueryTokenKind,
    pub(super) text: String,
    pub(super) offset: usize,
}

pub(super) fn tokenize_query(input: &str) -> Vec<QueryToken> {
    let mut answer = Vec::new();
    let mut indices = input.char_indices().peekable();
    while let Some((offset, current)) = indices.next() {
        if current.is_whitespace() {
            continue;
        }
        if current == '(' || current == ')' {
            answer.push(QueryToken {
                kind: if current == '(' {
                    QueryTokenKind::Left
                } else {
                    QueryTokenKind::Right
                },
                text: current.to_string(),
                offset,
            });
            continue;
        }
        let mut end = offset + current.len_utf8();
        while let Some((next_offset, next)) = indices.peek().copied() {
            if next.is_whitespace() || matches!(next, '(' | ')') {
                break;
            }
            indices.next();
            end = next_offset + next.len_utf8();
        }
        answer.push(QueryToken {
            kind: QueryTokenKind::Word,
            text: input[offset..end].to_owned(),
            offset,
        });
    }
    answer.push(QueryToken {
        kind: QueryTokenKind::End,
        text: String::new(),
        offset: input.len(),
    });
    answer
}

pub(super) fn starts_query_unary(token: &QueryToken) -> bool {
    token.kind == QueryTokenKind::Left
        || (token.kind == QueryTokenKind::Word
            && !matches!(
                token.text.to_ascii_lowercase().as_str(),
                "union" | "intersect" | "difference"
            ))
}

pub(super) fn query_keyword(value: &str) -> bool {
    matches!(
        value.to_ascii_lowercase().as_str(),
        "union" | "intersect" | "difference" | "effective"
    )
}
