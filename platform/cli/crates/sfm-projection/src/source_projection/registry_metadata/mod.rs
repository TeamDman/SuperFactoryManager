//! Audited registry metadata shared by Java projection and key inventories.
pub mod item_registry;
pub mod java_field_name;
pub mod registry_entry;
pub mod registry_id;
pub mod translation_key;

#[cfg(test)]
mod tests {
    use super::item_registry::ItemRegistry;
    use crate::sfm_template::Bindings;

    #[test]
    fn facet_attributes_keep_names_ids_and_keys_distinct() {
        let bindings = Bindings::reflect(&ItemRegistry::default()).unwrap();
        assert_eq!(
            bindings.interpolate("@@sfm.label_gun.java_field@@|@@sfm.label_gun.registry_id@@|@@sfm.label_gun.translation_key@@").unwrap(),
            "LABEL_GUN|labelgun|item.sfm.labelgun"
        );
    }
}

#[cfg(test)]
mod equivalence {
    use super::super::core_catalog::CoreCatalog;
    use super::super::render_java_source;
    use std::fs;
    use std::path::Path;

    #[test]
    fn audited_item_slice_is_byte_equivalent_for_every_catalog_projection() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(4)
            .unwrap();
        let loaded = CoreCatalog::load(repo, repo).unwrap();
        let source = fs::read_to_string(repo.join("platform/minecraft/core-liquid-template/src/main/java/ca/teamdman/sfm/common/registry/registration/SFMItems.java")).unwrap();
        let before = include_str!("sfm_items_before.java.txt");
        assert!(source.contains("@@sfm.registry."));
        for key in loaded.catalog.0.keys() {
            let context = loaded.context(key).unwrap();
            assert_eq!(
                render_java_source(before, &context).unwrap().as_bytes(),
                render_java_source(&source, &context).unwrap().as_bytes(),
                "projection {key}"
            );
        }
    }
}
