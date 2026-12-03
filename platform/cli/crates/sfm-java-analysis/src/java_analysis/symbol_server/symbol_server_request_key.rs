use super::super::DefinitionAtPositionRequest;
use super::super::JavaInteractionMapRequest;
use super::super::UsageAtPositionRequest;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct SymbolServerRequestKey {
    pub request_id: u64,
    pub request_generation: u64,
    pub workspace_generation: u64,
}

impl From<&DefinitionAtPositionRequest> for SymbolServerRequestKey {
    fn from(request: &DefinitionAtPositionRequest) -> Self {
        Self {
            request_id: request.request_id,
            request_generation: request.request_generation,
            workspace_generation: request.workspace.workspace_generation,
        }
    }
}

impl From<&UsageAtPositionRequest> for SymbolServerRequestKey {
    fn from(request: &UsageAtPositionRequest) -> Self {
        Self {
            request_id: request.request_id,
            request_generation: request.request_generation,
            workspace_generation: request.workspace.workspace_generation,
        }
    }
}

impl From<&JavaInteractionMapRequest> for SymbolServerRequestKey {
    fn from(request: &JavaInteractionMapRequest) -> Self {
        Self {
            request_id: request.request_id,
            request_generation: request.request_generation,
            workspace_generation: request.workspace.workspace_generation,
        }
    }
}
