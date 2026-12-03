use eyre::Result;
use sfm_projection::catalog_project_metadata::CatalogProjectMetadata;
use sfm_projection::core_catalog::CoreCatalog;
use std::sync::Arc;
use std::sync::OnceLock;

pub(super) struct MatrixInputs {
    pub(super) catalog: Arc<CoreCatalog>,
    pub(super) snapshot: OnceLock<Result<CatalogProjectMetadata, String>>,
}

impl MatrixInputs {
    pub(super) fn snapshot(&self) -> Result<&CatalogProjectMetadata> {
        self.snapshot
            .get_or_init(|| {
                CatalogProjectMetadata::load_shared(Arc::clone(&self.catalog))
                    .map_err(|error| format!("{error:#}"))
            })
            .as_ref()
            .map_err(|error| eyre::eyre!("{error}"))
    }
}
