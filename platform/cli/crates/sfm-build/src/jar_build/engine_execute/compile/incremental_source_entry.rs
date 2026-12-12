use facet::Facet;
use std::collections::BTreeMap;

/// Per-`.java` source compilation metadata stored in [`super::incremental_javac_manifest::IncrementalJavacManifest`].
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub(super) struct IncrementalSourceEntry {
    pub(super) content_hash: String,
    pub(super) is_mixin_or_package_info: bool,
    pub(super) emitted_classes: Vec<String>,
    pub(super) class_abis: BTreeMap<String, String>,
    pub(super) class_constant_hashes: BTreeMap<String, String>,
    pub(super) class_supertypes: BTreeMap<String, Vec<String>>,
    pub(super) referenced_classes: Vec<String>,
}
