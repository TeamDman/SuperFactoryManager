use super::source_variant::SourceVariant;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct ContextSelector {
    pub(super) minecraft_version: String,
    pub(super) features: BTreeMap<String, bool>,
}

pub(super) fn selector(variant: &SourceVariant) -> ContextSelector {
    ContextSelector {
        minecraft_version: variant.minecraft_version.clone(),
        features: variant.features.clone(),
    }
}
