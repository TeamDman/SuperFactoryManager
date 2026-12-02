use super::query_expression::QueryExpression;
use super::query_operator::QueryOperator;
use super::query_token::QueryToken;
use super::query_token::query_keyword;
use super::query_token::starts_query_unary;
use super::query_token::tokenize_query;
use super::query_token_kind::QueryTokenKind;
use eyre::Report;
use eyre::Result;
use eyre::eyre;
use std::fmt::Display;

pub(super) struct QueryParser {
    tokens: Vec<QueryToken>,
    position: usize,
}

impl QueryParser {
    pub(super) fn parse(input: &str) -> Result<QueryExpression> {
        let mut parser = Self {
            tokens: tokenize_query(input),
            position: 0,
        };
        let answer = parser.union()?;
        let trailing = parser.peek();
        if trailing.kind != QueryTokenKind::End {
            return Err(Self::error(
                format!("unexpected token '{}'", trailing.text),
                trailing,
            ));
        }
        Ok(answer)
    }

    fn union(&mut self) -> Result<QueryExpression> {
        let mut answer = self.difference()?;
        while self.take_word("union") {
            answer = QueryExpression::Binary {
                left: Box::new(answer),
                operator: QueryOperator::Union,
                right: Box::new(self.difference()?),
            };
        }
        Ok(answer)
    }

    fn difference(&mut self) -> Result<QueryExpression> {
        let mut answer = self.intersection()?;
        while self.take_word("difference") {
            answer = QueryExpression::Binary {
                left: Box::new(answer),
                operator: QueryOperator::Difference,
                right: Box::new(self.intersection()?),
            };
        }
        Ok(answer)
    }

    fn intersection(&mut self) -> Result<QueryExpression> {
        let mut answer = self.unary()?;
        loop {
            if self.take_word("intersect") || starts_query_unary(self.peek()) {
                answer = QueryExpression::Binary {
                    left: Box::new(answer),
                    operator: QueryOperator::Intersect,
                    right: Box::new(self.unary()?),
                };
            } else {
                return Ok(answer);
            }
        }
    }

    fn unary(&mut self) -> Result<QueryExpression> {
        if self.peek_word("effective") {
            self.take();
            self.expect(QueryTokenKind::Left, "expected '(' after effective")?;
            let child = self.union()?;
            self.expect(
                QueryTokenKind::Right,
                "expected ')' after effective expression",
            )?;
            return Ok(QueryExpression::Effective(Box::new(child)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<QueryExpression> {
        let token = self.take().clone();
        if token.kind == QueryTokenKind::Left {
            let child = self.union()?;
            self.expect(QueryTokenKind::Right, "expected ')' to close query group")?;
            return Ok(child);
        }
        if token.kind != QueryTokenKind::Word || query_keyword(&token.text) {
            return Err(Self::error("expected a query atom", &token));
        }
        Ok(QueryExpression::Atom(token.text))
    }

    fn peek(&self) -> &QueryToken {
        &self.tokens[self.position]
    }

    fn take(&mut self) -> &QueryToken {
        let position = self.position;
        if self.tokens[position].kind != QueryTokenKind::End {
            self.position += 1;
        }
        &self.tokens[position]
    }

    fn peek_word(&self, value: &str) -> bool {
        let token = self.peek();
        token.kind == QueryTokenKind::Word && token.text.eq_ignore_ascii_case(value)
    }

    fn take_word(&mut self, value: &str) -> bool {
        if !self.peek_word(value) {
            return false;
        }
        self.take();
        true
    }

    fn expect(&mut self, kind: QueryTokenKind, message: &str) -> Result<()> {
        let token = self.take().clone();
        if token.kind != kind {
            return Err(Self::error(message, &token));
        }
        Ok(())
    }

    fn error(message: impl Display, token: &QueryToken) -> Report {
        eyre!("{message} at query offset {}", token.offset)
    }
}

/// Normalize a release-review query using the frozen precedence rules.
///
/// # Errors
///
/// Returns an error when the expression is malformed.
pub fn normalize_query(expression: &str) -> Result<String> {
    Ok(QueryParser::parse(expression)?.normalized())
}
