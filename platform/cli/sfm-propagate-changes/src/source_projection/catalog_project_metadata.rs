use super::catalog_owned_project::collect_catalog_project_from_metadata;
use super::context::ProjectionContext;
use super::core_catalog::CoreCatalog;
use super::core_file_inventory::CoreFileInventory;
use super::core_inputs::CoreProjectInputs;
use super::core_inputs::CoreSelection;
use super::projection_environment::ProjectionEnvironment;
use eyre::Result;
use std::sync::Arc;

/// Catalog targets and their build requirements for template selection.
pub(crate) struct CatalogProjectMetadata {
    pub(super) catalog: Arc<CoreCatalog>,
    inputs: CoreProjectInputs,
}

impl CatalogProjectMetadata {
    pub(crate) fn load(catalog: CoreCatalog) -> Result<Self> {
        let inputs = CoreProjectInputs::for_catalog(&catalog)?;
        Ok(Self {
            catalog: Arc::new(catalog),
            inputs,
        })
    }

    pub(super) fn select(
        &self,
        context: &ProjectionContext,
        source_inventory: &CoreFileInventory,
    ) -> Result<CoreSelection> {
        self.inputs
            .select_from_validated_metadata(context, source_inventory)
    }

    pub(crate) fn check_projection(&self, projection_key: &str) -> Result<()> {
        collect_catalog_project_from_metadata(self, projection_key, false)?
            .check_generated_files()?;
        Ok(())
    }

    pub(crate) fn projection_environment(&self, key: &str) -> Result<ProjectionEnvironment> {
        Ok(self.catalog.catalog.entry(key)?.environment)
    }
}
