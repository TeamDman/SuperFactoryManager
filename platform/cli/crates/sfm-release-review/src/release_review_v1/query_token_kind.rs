#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum QueryTokenKind {
    Word,
    Left,
    Right,
    End,
}
