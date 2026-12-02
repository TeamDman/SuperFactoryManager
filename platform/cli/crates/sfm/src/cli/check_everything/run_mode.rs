#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum RunMode {
    Sync,
    Build,
    Matrix,
}
