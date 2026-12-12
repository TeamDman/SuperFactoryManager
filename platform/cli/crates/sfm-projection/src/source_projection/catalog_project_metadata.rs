use super::catalog_owned_project::collect_catalog_project_from_metadata;
use super::context::ProjectionContext;
use super::core_catalog::CoreCatalog;
use super::core_file_inventory::CoreFileInventory;
use super::core_inputs::CORE_ROOT;
use super::core_inputs::CoreInputSnapshot;
use super::core_inputs::CoreProjectInputs;
use super::core_inputs::CoreSelection;
use super::core_inputs::SnapshotInput;
use super::core_inputs::collect_core_artifacts_from_files;
use super::core_inputs::discover_inputs;
use super::projection_environment::ProjectionEnvironment;
use super::sync::ProjectedArtifact;
use eyre::Result;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Catalog targets and their build requirements for template selection.
pub struct CatalogProjectMetadata {
    pub catalog: Arc<CoreCatalog>,
    pub(super) inputs: CoreProjectInputs,
    pub(super) inventory: CoreFileInventory,
    files: BTreeMap<String, SnapshotInput>,
}

impl CatalogProjectMetadata {
    ///
    /// # Errors
    /// Fails if catalog inputs cannot be resolved or read.
    pub fn load(catalog: CoreCatalog) -> Result<Self> {
        Self::load_shared(Arc::new(catalog))
    }

    ///
    /// # Errors
    /// Fails if catalog inputs cannot be resolved or read.
    #[tracing::instrument(level = "info", skip_all, name = "catalog_project_metadata_load")]
    pub fn load_shared(catalog: Arc<CoreCatalog>) -> Result<Self> {
        let inputs = CoreProjectInputs::for_catalog(&catalog)?;
        let mut snapshot = CoreInputSnapshot::default();
        let inventory = discover_inputs(&catalog.repo_root.join(CORE_ROOT), Some(&mut snapshot))?;
        Ok(Self {
            catalog,
            inputs,
            inventory,
            files: snapshot.files,
        })
    }

    ///
    /// # Errors
    /// Fails if the source inventory cannot be serialized.
    pub fn inventory_identity(&self) -> Result<String> {
        self.inventory.identity()
    }

    ///
    /// # Errors
    /// Fails if the authored path is absent from the inventory.
    pub fn input_identity(&self, authored_path: &str) -> Result<&str> {
        let relative = super::core_inputs::authored_input_selector(authored_path)?;
        self.files
            .get(relative)
            .map(SnapshotInput::identity)
            .ok_or_else(|| eyre::eyre!("Missing captured template input: {relative}"))
    }

    ///
    /// # Errors
    /// Fails when selected inputs cannot be collected or rendered.
    pub fn render_comparison_inputs(
        &self,
        context: &ProjectionContext,
    ) -> Result<BTreeMap<String, ProjectedArtifact>> {
        let selection = self.select(context, &self.inventory)?;
        super::core_inputs::validate_collection_selection(&selection, context)?;
        self.render(context, &selection)
    }

    pub(super) fn select(
        &self,
        context: &ProjectionContext,
        source_inventory: &CoreFileInventory,
    ) -> Result<CoreSelection> {
        self.inputs
            .select_from_validated_metadata(context, source_inventory)
    }

    ///
    /// # Errors
    /// Fails when the projection or its generated files do not match the catalog.
    pub fn check_projection(&self, projection_key: &str) -> Result<()> {
        collect_catalog_project_from_metadata(self, projection_key, false)?
            .check_generated_files()?;
        Ok(())
    }

    pub(super) fn render(
        &self,
        context: &ProjectionContext,
        selection: &CoreSelection,
    ) -> Result<BTreeMap<String, ProjectedArtifact>> {
        collect_core_artifacts_from_files(selection, context, &self.files)
    }

    pub(super) fn render_output_bytes(
        &self,
        context: &ProjectionContext,
        selection: &CoreSelection,
    ) -> Result<BTreeMap<String, Cow<'_, [u8]>>> {
        super::core_inputs::collect_core_output_bytes(selection, context, &self.files)
    }

    ///
    /// # Errors
    /// Fails if the projection key is unknown.
    pub fn projection_environment(&self, key: &str) -> Result<ProjectionEnvironment> {
        Ok(self.catalog.catalog.entry(key)?.environment)
    }
}
