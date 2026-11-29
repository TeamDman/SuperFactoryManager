use super::registry_entry::RegistryEntry;
use super::translation_key::TranslationKey;
use facet::Facet;
use facet::HasFields;
use facet::Peek;

/// Facet field names identify the audited entries in SFM templates.
#[derive(Clone, Debug, Facet)]
pub struct ItemRegistry {
    pub label_gun: RegistryEntry,
    pub experience_shard: RegistryEntry,
    pub experience_goop: RegistryEntry,
}

impl ItemRegistry {
    pub(in crate::source_projection) fn translation_key_for(
        &self,
        java_field: &str,
    ) -> Option<&TranslationKey> {
        let entries = Peek::new(self).into_struct().ok()?;
        entries.fields().find_map(|(_, field)| {
            let entry = field.get::<RegistryEntry>().ok()?;
            (entry.java_field.0 == java_field).then_some(&entry.translation_key)
        })
    }
}

impl Default for ItemRegistry {
    fn default() -> Self {
        Self {
            label_gun: RegistryEntry::item("LABEL_GUN", "labelgun"),
            experience_shard: RegistryEntry::item("EXPERIENCE_SHARD", "xp_shard"),
            experience_goop: RegistryEntry::item("EXPERIENCE_GOOP", "xp_goop"),
        }
    }
}
