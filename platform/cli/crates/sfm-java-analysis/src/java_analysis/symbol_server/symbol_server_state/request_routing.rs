use super::super::super::DefinitionWorkspaceIdentityInput;
use super::super::super::SymbolServerErrorDisposition;
use super::super::symbol_server_effect::SymbolServerEffect;
use super::super::symbol_server_request_key::SymbolServerRequestKey;
use super::super::symbol_server_request_kind::SymbolServerRequestKind;
use super::SymbolServerState;

impl SymbolServerState {
    pub(super) fn request_identity_rejection(
        &mut self,
        key: SymbolServerRequestKey,
        request_workspace: &DefinitionWorkspaceIdentityInput,
        validation: eyre::Result<()>,
        kind: SymbolServerRequestKind,
    ) -> Option<SymbolServerEffect> {
        let request_label = match kind {
            SymbolServerRequestKind::Definition => "definition",
            SymbolServerRequestKind::UsageAtPosition => "usage-at-position",
            SymbolServerRequestKind::JavaInteractionMap => "java-interaction-map",
        };
        if key.request_id == 0 {
            return Some(Self::protocol_error_effect(
                "invalid-request-id",
                format!("{request_label} request id must be positive"),
                SymbolServerErrorDisposition::Request,
                Some(key.request_id),
                Some(key.request_generation),
            ));
        }
        if self
            .highest_request_id
            .is_some_and(|highest| key.request_id <= highest)
        {
            return Some(Self::protocol_error_effect(
                "stale-request-id",
                "symbol-server request ids must be unique and strictly increasing across request kinds",
                SymbolServerErrorDisposition::Request,
                Some(key.request_id),
                Some(key.request_generation),
            ));
        }
        self.highest_request_id = Some(key.request_id);
        self.pre_cancelled
            .retain(|request_id, _| *request_id >= key.request_id);

        if let Err(error) = validation {
            return Some(Self::request_error_effect(
                kind,
                key,
                format!("invalid-{request_label}-request"),
                error.to_string(),
                false,
            ));
        }
        let workspace_generation = self.workspace.request_workspace.workspace_generation;
        if key.workspace_generation != workspace_generation {
            return Some(Self::request_error_effect(
                kind,
                key,
                "stale-workspace-generation",
                format!(
                    "{request_label} targets workspace generation {}, but server is at {workspace_generation}",
                    key.workspace_generation
                ),
                true,
            ));
        }
        (request_workspace != &self.workspace.request_workspace).then(|| {
            Self::request_error_effect(
                kind,
                key,
                "workspace-identity-mismatch",
                format!(
                    "{request_label} request workspace does not exactly match the worker-served workspace identity"
                ),
                true,
            )
        })
    }

    fn request_error_effect(
        kind: SymbolServerRequestKind,
        key: SymbolServerRequestKey,
        code: impl Into<String>,
        message: impl Into<String>,
        retryable: bool,
    ) -> SymbolServerEffect {
        let code = code.into();
        let message = message.into();
        match kind {
            SymbolServerRequestKind::Definition => {
                Self::definition_error_effect(key, code, message, retryable)
            }
            SymbolServerRequestKind::UsageAtPosition => {
                Self::usage_at_position_error_effect(key, code, message, retryable)
            }
            SymbolServerRequestKind::JavaInteractionMap => {
                Self::java_interaction_map_error_effect(key, code, message, retryable)
            }
        }
    }

    pub(super) fn request_cancelled_effect(
        kind: SymbolServerRequestKind,
        key: SymbolServerRequestKey,
        reason: impl Into<String>,
    ) -> SymbolServerEffect {
        let reason = reason.into();
        match kind {
            SymbolServerRequestKind::Definition => Self::definition_cancelled_effect(key, reason),
            SymbolServerRequestKind::UsageAtPosition => {
                Self::usage_at_position_cancelled_effect(key, reason)
            }
            SymbolServerRequestKind::JavaInteractionMap => {
                Self::java_interaction_map_cancelled_effect(key, reason)
            }
        }
    }
}
