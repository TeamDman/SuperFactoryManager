#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum QueryOperator {
    Union,
    Intersect,
    Difference,
}

impl QueryOperator {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Union => "union",
            Self::Intersect => "intersect",
            Self::Difference => "difference",
        }
    }
}
