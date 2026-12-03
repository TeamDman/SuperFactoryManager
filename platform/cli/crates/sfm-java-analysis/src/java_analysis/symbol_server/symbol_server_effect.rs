use super::super::DefinitionAtPositionRequest;
use super::super::JavaInteractionMapRequest;
use super::super::SymbolServerFrame;
use super::super::UsageAtPositionRequest;
use crate::cancellation::CancellationToken;

#[derive(Clone, Debug)]
pub enum SymbolServerEffect {
    Send(Box<SymbolServerFrame>),
    StartDefinition {
        request: Box<DefinitionAtPositionRequest>,
        cancellation_token: CancellationToken,
    },
    StartUsageAtPosition {
        request: Box<UsageAtPositionRequest>,
        cancellation_token: CancellationToken,
    },
    StartJavaInteractionMap {
        request: Box<JavaInteractionMapRequest>,
        cancellation_token: CancellationToken,
    },
}

impl SymbolServerEffect {
    pub(super) fn send(frame: SymbolServerFrame) -> Self {
        Self::Send(Box::new(frame))
    }
}
