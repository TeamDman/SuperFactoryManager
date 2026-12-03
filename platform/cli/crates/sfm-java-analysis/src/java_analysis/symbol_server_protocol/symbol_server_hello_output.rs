use super::symbol_server_capability::SymbolServerCapability;
use super::symbol_server_workspace_output::SymbolServerWorkspaceOutput;
use facet::Facet;

#[derive(Facet, Clone, Debug, Eq, PartialEq)]
pub struct SymbolServerHelloOutput {
    pub protocol_schema: String,
    pub server_name: String,
    pub server_version: String,
    pub capabilities: Vec<SymbolServerCapability>,
    pub max_frame_bytes: u64,
    pub max_pending_definitions: u64,
    pub workspace: SymbolServerWorkspaceOutput,
}
