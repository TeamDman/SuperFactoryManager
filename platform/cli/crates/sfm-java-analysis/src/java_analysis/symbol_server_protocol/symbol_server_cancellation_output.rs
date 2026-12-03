use super::symbol_server_cancellation_status::SymbolServerCancellationStatus;
use facet::Facet;

#[derive(Facet, Clone, Debug, Eq, PartialEq)]
pub struct SymbolServerCancellationOutput {
    pub request_id: u64,
    pub request_generation: u64,
    pub workspace_generation: u64,
    pub status: SymbolServerCancellationStatus,
}
