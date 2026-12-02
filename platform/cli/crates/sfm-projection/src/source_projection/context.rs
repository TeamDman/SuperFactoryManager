//! Typed projection inputs for SFM directive expressions and metadata fields.

use super::registry_metadata::item_registry::ItemRegistry;
use crate::sfm_template::Bindings;
use eyre::Result;
use facet::Facet;
use std::collections::BTreeMap;

/// Values available to a source projection. Unregistered flags stay absent.
#[derive(Clone, Debug, Facet)]
pub struct ProjectionContext {
    pub mod_version: Option<String>,
    pub minecraft_version: String,
    pub preset: String,
    pub environment: String,
    pub projection_key: String,
    pub features: BTreeMap<String, bool>,
    pub targets: BTreeMap<String, bool>,
}

#[derive(Facet)]
struct SourceFields<'a> {
    projection: &'a ProjectionContext,
    registry: ItemRegistry,
}

impl ProjectionContext {
    pub(super) fn bindings(&self) -> Result<Bindings> {
        Bindings::reflect(&SourceFields {
            projection: self,
            registry: ItemRegistry::default(),
        })?
        .with_default_scope("projection")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_fields_read_the_typed_projection_and_registry() -> Result<()> {
        let mut context = ProjectionContext {
            mod_version: Some("4.34.0".to_owned()),
            minecraft_version: "1.19.2".to_owned(),
            preset: "released-4.34.0".to_owned(),
            environment: "release".to_owned(),
            projection_key: "sfm-4.34.0/mc-1.19.2".to_owned(),
            features: BTreeMap::from([("touch_display".to_owned(), false)]),
            targets: BTreeMap::from([("forge".to_owned(), true)]),
        };
        let fields = context.bindings()?;
        assert_eq!(fields.string("minecraft_version")?, "1.19.2");
        assert!(fields.boolean("targets.forge")?);
        assert!(!fields.boolean("features.touch_display")?);
        drop(fields.boolean("features.unregistered").unwrap_err());
        assert_eq!(
            fields.interpolate("@@sfm.projection.features.touch_display@@")?,
            "false"
        );
        for path in ["mod_version", "features.touch_display"] {
            let error = fields.interpolate(&format!("@@sfm.{path}@@")).unwrap_err();
            assert_eq!(
                error.to_string(),
                format!("unknown template field '{path}'")
            );
        }
        assert_eq!(
            fields.interpolate("{{ Java }} @@sfm.projection.mod_version@@ @@sfm.registry.label_gun.registry_id@@\r\n")?,
            "{{ Java }} 4.34.0 labelgun\r\n"
        );
        context.mod_version = None;
        drop(
            context
                .bindings()?
                .interpolate("@@sfm.projection.mod_version@@")
                .unwrap_err(),
        );
        Ok(())
    }
}
