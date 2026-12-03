use super::declared_member::DeclaredMember;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(super) struct ClassContext {
    pub(super) owner: String,
    pub(super) superclass: Option<String>,
    pub(super) fields: BTreeMap<String, String>,
    pub(super) declared_members: Vec<DeclaredMember>,
}
