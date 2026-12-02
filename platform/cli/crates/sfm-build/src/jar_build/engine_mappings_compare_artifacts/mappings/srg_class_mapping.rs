use super::srg_method_mapping::SrgMethodMapping;
use std::collections::BTreeMap;

#[derive(Debug)]
pub(super) struct SrgClassMapping {
    pub(super) fields: BTreeMap<String, String>,
    pub(super) methods: BTreeMap<(String, String), SrgMethodMapping>,
}
