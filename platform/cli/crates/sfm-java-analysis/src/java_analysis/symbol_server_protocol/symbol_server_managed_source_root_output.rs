use facet::Facet;

/// Canonical local mapping for a source domain managed outside the editable
/// workspace roots. The resolver and address scheme are explicit so clients
/// can open contributed addresses without reconstructing cache paths.
#[derive(Facet, Clone, Debug, Eq, PartialEq)]
pub struct SymbolServerManagedSourceRootOutput {
    pub resolver_id: String,
    pub address_scheme: String,
    pub root_address: String,
    pub resolver_identity: String,
    pub canonical_absolute_path: String,
    pub root_id: String,
    pub source_set: String,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub portable_root_path: Option<String>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub report_prefix: Option<String>,
}
