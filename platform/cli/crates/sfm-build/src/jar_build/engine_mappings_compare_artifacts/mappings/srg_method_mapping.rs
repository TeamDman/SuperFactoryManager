use std::collections::BTreeMap;

#[derive(Debug)]
pub(super) struct SrgMethodMapping {
    pub(super) srg_name: String,
    pub(super) parameters: BTreeMap<usize, String>,
    pub(super) is_static: bool,
}
