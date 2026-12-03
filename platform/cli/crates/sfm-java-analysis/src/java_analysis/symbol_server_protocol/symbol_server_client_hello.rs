use super::symbol_server_capability::SymbolServerCapability;
use facet::Facet;

#[derive(Facet, Clone, Debug, Eq, PartialEq)]
pub struct SymbolServerClientHello {
    pub protocol_schema: String,
    pub client_name: String,
    pub client_version: String,
    pub capabilities: Vec<SymbolServerCapability>,
    pub max_frame_bytes: u64,
}
