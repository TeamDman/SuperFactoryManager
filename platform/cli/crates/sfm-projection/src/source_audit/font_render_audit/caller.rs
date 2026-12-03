#[derive(Clone, Debug)]
pub(super) struct Caller {
    pub(super) owner: String,
    pub(super) member: String,
    pub(super) descriptor: Option<String>,
    pub(super) declaration: String,
    pub(super) returns_value: bool,
}
