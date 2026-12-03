use super::ValidatedCoreInputs;
use super::build_target_metadata::BuildTargetMetadata;
use super::build_target_metadata::expected_build_target;
use super::build_target_metadata::supported_target;
use super::core_selection::CoreSelection;
use super::select_core_inputs::select_validated_core_inputs;
use super::select_core_inputs::validate_inventory_paths;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::core_catalog::CoreCatalog;
use crate::source_projection::core_file_inventory::CoreFileInventory;
use crate::source_projection::sfm_projection_feature_registry::SfmProjectionFeatureRegistry;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct CoreProjectInputs {
    pub targets: BTreeMap<String, BuildTargetMetadata>,
}

impl CoreProjectInputs {
    /// Derive the loader and Java version for the targets declared in the catalog.
    /// File selection comes from the project-shaped source tree.
    ///
    /// # Errors
    ///
    /// Rejects an unsupported Minecraft version.
    pub fn for_catalog(catalog: &CoreCatalog) -> Result<Self> {
        let targets = catalog
            .catalog
            .0
            .values()
            .map(|entry| {
                let target = entry.target_id()?;
                let (loader, java_major) = expected_build_target(target);
                Ok((
                    target.to_owned(),
                    BuildTargetMetadata {
                        java_major,
                        loader: loader.to_owned(),
                    },
                ))
            })
            .collect::<Result<_>>()?;
        Ok(Self { targets })
    }

    /// Verify the loader and Java version for each supported build target.
    ///
    /// # Errors
    ///
    /// Rejects an empty target set, an unknown target, or incompatible build requirements.
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.targets.is_empty(),
            "catalog declares no build targets"
        );
        for (id, target) in &self.targets {
            ensure!(supported_target(id), "unsupported core build target `{id}`");
            let (loader, java_major) = expected_build_target(id);
            ensure!(
                target.loader == loader && target.java_major == java_major,
                "core target `{id}` requires loader `{loader}` and Java {java_major}"
            );
        }
        Ok(())
    }
}

impl CoreProjectInputs {
    pub(in crate::source_projection) fn validated_selector<'a>(
        &'a self,
        registry: &'a SfmProjectionFeatureRegistry,
        inventory: &'a CoreFileInventory,
    ) -> Result<ValidatedCoreInputs<'a>> {
        self.validate()?;
        validate_inventory_paths(inventory)?;
        Ok(ValidatedCoreInputs {
            metadata: self,
            registry,
            inventory,
        })
    }

    pub(in crate::source_projection) fn select_from_validated_metadata(
        &self,
        context: &ProjectionContext,
        source_inventory: &CoreFileInventory,
    ) -> Result<CoreSelection> {
        validate_inventory_paths(source_inventory)?;
        select_validated_core_inputs(self, context, source_inventory)
    }
}
