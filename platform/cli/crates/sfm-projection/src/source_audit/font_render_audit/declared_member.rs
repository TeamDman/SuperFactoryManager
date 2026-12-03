#[derive(Clone, Debug)]
pub(super) struct DeclaredMember {
    pub(super) name: String,
    pub(super) descriptor: Option<String>,
}
