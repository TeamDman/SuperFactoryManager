use super::symbol_server_workspace_output::SymbolServerWorkspaceOutput;
use facet::Facet;

#[derive(Facet, Clone, Debug, Eq, PartialEq)]
pub struct SymbolServerWorkspaceGenerationOutput {
    pub workspace: SymbolServerWorkspaceOutput,
    pub cancelled_requests: u64,
}
