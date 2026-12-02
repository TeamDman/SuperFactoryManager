use super::query_operator::QueryOperator;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum QueryExpression {
    Atom(String),
    Effective(Box<QueryExpression>),
    Binary {
        left: Box<QueryExpression>,
        operator: QueryOperator,
        right: Box<QueryExpression>,
    },
}

impl QueryExpression {
    pub(super) fn normalized(&self) -> String {
        match self {
            Self::Atom(value) => value.clone(),
            Self::Effective(expression) => format!("effective({})", expression.normalized()),
            Self::Binary {
                left,
                operator,
                right,
            } => format!(
                "({} {} {})",
                left.normalized(),
                operator.name(),
                right.normalized()
            ),
        }
    }
}
