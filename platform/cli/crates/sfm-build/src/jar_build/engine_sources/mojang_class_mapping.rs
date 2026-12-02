use crate::jar_build::engine::engine_mappings_compare_artifacts::MojangMethodMapping;
use std::collections::BTreeMap;

#[derive(Debug)]
pub(in crate::jar_build::engine) struct MojangClassMapping {
    pub(in crate::jar_build::engine) official_slash: String,
    pub(in crate::jar_build::engine) obf: String,
    pub(in crate::jar_build::engine) fields: BTreeMap<String, String>,
    pub(in crate::jar_build::engine) methods: BTreeMap<(String, String), MojangMethodMapping>,
}
