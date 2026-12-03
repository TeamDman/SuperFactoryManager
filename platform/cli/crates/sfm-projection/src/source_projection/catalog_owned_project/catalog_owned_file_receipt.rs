use crate::source_projection::reference_associations::ReferenceAssociations;
use facet::Facet;

#[derive(Clone, Debug, Eq, Facet, PartialEq)]
pub struct CatalogOwnedFileReceipt {
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub related_references: Option<ReferenceAssociations>,
    pub authored_input: String,
    pub declared_template: bool,
    pub source_sha256: String,
    pub source_bytes: u64,
    pub output_sha256: String,
    pub output_bytes: u64,
}
