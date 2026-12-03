use super::EntitySelector;
use super::SfmPath;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PathExpressionNode {
    /// One concrete path.
    Literal(SfmPath),
    /// Members of one or more selected selection objects.
    Members(EntitySelector),
    /// Immediate children of subjects produced by another expression.
    Children(Box<Self>),
    /// Set union.
    Union(Vec<Self>),
    /// Set intersection.
    Intersection(Vec<Self>),
    /// Include minus one or more exclusions.
    Difference {
        /// Included expression.
        include: Box<Self>,
        /// Excluded expressions.
        exclude: Vec<Self>,
    },
}

impl PathExpressionNode {
    pub(super) fn canonical(&self) -> String {
        match self {
            Self::Literal(path) => path.canonical(),
            Self::Members(selector) => format!("members({})", selector.canonical()),
            Self::Children(expression) => format!("children({})", expression.canonical()),
            Self::Union(expressions) => canonical_path_call("union", expressions),
            Self::Intersection(expressions) => canonical_path_call("intersection", expressions),
            Self::Difference { include, exclude } => format!(
                "difference({},{})",
                include.canonical(),
                exclude
                    .iter()
                    .map(Self::canonical)
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        }
    }
}

fn canonical_path_call(name: &str, expressions: &[PathExpressionNode]) -> String {
    format!(
        "{name}({})",
        expressions
            .iter()
            .map(PathExpressionNode::canonical)
            .collect::<Vec<_>>()
            .join(",")
    )
}
