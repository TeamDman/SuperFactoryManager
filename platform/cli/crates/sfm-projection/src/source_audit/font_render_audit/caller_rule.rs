#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct CallerRule {
    pub(super) owner: String,
    pub(super) member: String,
    pub(super) descriptor: String,
}
