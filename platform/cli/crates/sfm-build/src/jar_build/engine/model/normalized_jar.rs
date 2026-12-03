use sfm_core::hash::ContentHash;
use std::collections::BTreeMap;

#[derive(Debug)]
pub(in crate::jar_build::engine) struct NormalizedJar {
    pub(in crate::jar_build::engine) entries: BTreeMap<String, ContentHash>,
    pub(in crate::jar_build::engine) manifest_hash: Option<ContentHash>,
    pub(in crate::jar_build::engine) total_entries: usize,
}
