use std::collections::BTreeMap;

/// One named ordinary source witness, or an explicit absent-file witness.
#[derive(Clone, Debug)]
pub struct SourceVariant {
    pub id: String,
    pub minecraft_version: String,
    /// The complete registered boolean map, including disabled features.
    pub features: BTreeMap<String, bool>,
    pub source: Option<Vec<u8>>,
}
