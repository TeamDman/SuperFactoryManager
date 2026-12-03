use super::build_target_metadata::BuildTargetMetadata;
use super::selected_core_input::SelectedCoreInput;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CoreSelection {
    pub target_id: String,
    pub build_target: BuildTargetMetadata,
    pub inputs: BTreeMap<String, SelectedCoreInput>,
    pub omitted_paths: BTreeSet<String>,
    pub(super) minecraft_version: String,
    pub(super) feature_flags: BTreeMap<String, bool>,
    pub(super) target_flags: BTreeMap<String, bool>,
}
