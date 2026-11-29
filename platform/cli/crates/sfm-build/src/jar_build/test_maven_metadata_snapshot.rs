use std::collections::BTreeMap;
#[derive(Debug)]
pub struct TestMavenMetadataSnapshot {
    pub identity: String,
    pub catalog: Option<Vec<u8>>,
    pub files: BTreeMap<String, Vec<u8>>,
    pub missing: BTreeMap<String, String>,
}
