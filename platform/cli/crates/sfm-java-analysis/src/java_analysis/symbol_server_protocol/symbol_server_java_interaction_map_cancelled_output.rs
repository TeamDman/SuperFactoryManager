use facet::Facet;

#[derive(Facet, Clone, Debug, Eq, PartialEq)]
pub struct SymbolServerJavaInteractionMapCancelledOutput {
    pub request_id: u64,
    pub request_generation: u64,
    pub workspace_generation: u64,
    pub reason: String,
}
