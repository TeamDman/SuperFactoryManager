use super::catalog_owned_file_receipt::CatalogOwnedFileReceipt;
use crate::source_projection::projection_environment::ProjectionEnvironment;
use facet::Facet;
use std::collections::BTreeMap;

pub const RECEIPT_SCHEMA: &str = "sfm:catalog_owned_project@2";

pub(super) const LEGACY_RECEIPT_SCHEMA: &str = "sfm:catalog_owned_project@1";

/// Portable ownership evidence, not a dependency profile or build result.
#[derive(Clone, Debug, Eq, Facet, PartialEq)]
#[facet(invariants = CatalogOwnedProjectReceipt::has_expected_inventory_fields)]
pub struct CatalogOwnedProjectReceipt {
    pub schema: String,
    pub scope: String,
    pub projection_key: String,
    pub environment: ProjectionEnvironment,
    pub target_id: String,
    pub minecraft_version: String,
    pub java_major: u16,
    pub loader: String,
    pub context_identity: String,
    pub project_dir: String,
    pub catalog_sha256: String,
    pub feature_definitions_sha256: String,
    // V1 bound the old input manifest here. Preserve its bytes when reading archived receipts.
    #[facet(rename = "project_inputs_sha256", default, skip_serializing_if = Option::is_none)]
    pub legacy_project_inputs_sha256: Option<String>,
    pub authored_source_inventory_sha256: String,
    pub generated_source_inventory_sha256: String,
    pub files: BTreeMap<String, CatalogOwnedFileReceipt>,
}

impl CatalogOwnedProjectReceipt {
    fn has_expected_inventory_fields(&self) -> bool {
        match self.schema.as_str() {
            RECEIPT_SCHEMA => self.legacy_project_inputs_sha256.is_none(),
            LEGACY_RECEIPT_SCHEMA => self.legacy_project_inputs_sha256.is_some(),
            _ => false,
        }
    }
}
