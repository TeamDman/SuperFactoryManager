use super::core_project_inputs::CoreProjectInputs;
use super::core_selection::CoreSelection;
use super::select_core_inputs::select_validated_core_inputs;
use crate::source_projection::context::ProjectionContext;
use crate::source_projection::core_file_inventory::CoreFileInventory;
use crate::source_projection::sfm_projection_feature_registry::SfmProjectionFeatureRegistry;
use eyre::Result;
use eyre::ensure;

/// Every selected or omitted path belongs to this validated, borrowed inventory.
pub(in crate::source_projection) struct ValidatedCoreInputs<'a> {
    pub(super) metadata: &'a CoreProjectInputs,
    pub(super) registry: &'a SfmProjectionFeatureRegistry,
    pub(super) inventory: &'a CoreFileInventory,
}

impl ValidatedCoreInputs<'_> {
    pub(in crate::source_projection) fn select(
        &self,
        context: &ProjectionContext,
    ) -> Result<CoreSelection> {
        ensure!(
            context
                .features
                .keys()
                .map(String::as_str)
                .eq(self.registry.names()),
            "validated selector feature registry changed"
        );
        select_validated_core_inputs(self.metadata, context, self.inventory)
    }
}
