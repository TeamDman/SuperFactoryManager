use super::symbol_server_error_disposition::SymbolServerErrorDisposition;
use facet::Facet;

#[derive(Facet, Clone, Debug, Eq, PartialEq)]
pub struct SymbolServerErrorOutput {
    pub code: String,
    pub message: String,
    pub disposition: SymbolServerErrorDisposition,
    pub request_id: Option<u64>,
    pub request_generation: Option<u64>,
}
