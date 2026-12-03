use super::super::super::SYMBOL_SERVER_USAGE_AT_POSITION_SCHEMA;
use super::super::super::SymbolServerCapability;
use super::super::super::SymbolServerFrame;
use super::super::super::SymbolServerUsageAtPositionCancelledOutput;
use super::super::super::SymbolServerUsageAtPositionErrorOutput;
use super::super::super::USAGE_AT_POSITION_RESULT_SCHEMA;
use super::super::super::UsageAtPositionRequest;
use super::super::super::UsageAtPositionResult;
use super::super::pending_request::PendingRequest;
use super::super::symbol_server_effect::SymbolServerEffect;
use super::super::symbol_server_engine_error::SymbolServerEngineError;
use super::super::symbol_server_request_key::SymbolServerRequestKey;
use super::super::symbol_server_request_kind::SymbolServerRequestKind;
use super::SymbolServerState;

impl SymbolServerState {
    /// Finish a previously emitted usage-at-position effect.
    ///
    /// Late completions after cancellation are consumed without a second
    /// terminal response.
    #[must_use]
    pub fn finish_usage_at_position(
        &mut self,
        key: SymbolServerRequestKey,
        completion: Result<UsageAtPositionResult, SymbolServerEngineError>,
    ) -> Vec<SymbolServerEffect> {
        let Some(pending) = self.pending.remove(&key.request_id) else {
            return Vec::new();
        };
        if pending.key != key || pending.kind != SymbolServerRequestKind::UsageAtPosition {
            self.pending.insert(pending.key.request_id, pending);
            return self.fatal_protocol_error(
                "engine-completion-key-mismatch",
                "usage-at-position engine completion identity did not match its pending request",
            );
        }
        let mut effects = Vec::new();
        if !pending.terminal_sent {
            match completion {
                Ok(result) if usage_at_position_result_matches_key(&result, key) => {
                    effects.push(SymbolServerEffect::send(
                        SymbolServerFrame::UsageAtPositionResult {
                            schema: SYMBOL_SERVER_USAGE_AT_POSITION_SCHEMA.to_owned(),
                            result: Box::new(result),
                        },
                    ));
                }
                Ok(_) => {
                    effects.push(Self::usage_at_position_error_effect(
                        key,
                        "engine-result-identity-mismatch",
                        "usage-at-position engine returned a result for a different request",
                        false,
                    ));
                    effects.extend(self.fatal_protocol_error(
                        "engine-result-identity-mismatch",
                        "usage-at-position engine returned a result for a different request",
                    ));
                }
                Err(error) => effects.push(Self::usage_at_position_error_effect(
                    key,
                    error.code,
                    error.message,
                    error.retryable,
                )),
            }
        }
        effects.extend(self.finish_drain_if_ready());
        effects
    }

    pub(super) fn handle_usage_at_position(
        &mut self,
        request: UsageAtPositionRequest,
    ) -> Vec<SymbolServerEffect> {
        let key = SymbolServerRequestKey::from(&request);
        if !self
            .negotiated_capabilities
            .contains(&SymbolServerCapability::UsageAtPosition)
        {
            return vec![Self::usage_at_position_error_effect(
                key,
                "capability-not-negotiated",
                "usage-at-position was not negotiated during the symbol-server handshake",
                false,
            )];
        }
        if let Some(rejection) = self.request_identity_rejection(
            key,
            &request.workspace,
            request.validate(),
            SymbolServerRequestKind::UsageAtPosition,
        ) {
            return vec![rejection];
        }

        let mut effects = Vec::new();
        if let Some(pre_cancelled) = self.pre_cancelled.remove(&key.request_id) {
            if pre_cancelled.key == key {
                effects.push(Self::usage_at_position_cancelled_effect(
                    key,
                    pre_cancelled.reason,
                ));
            } else {
                effects.push(Self::usage_at_position_error_effect(
                    key,
                    "stale-cancellation-generation",
                    "a pre-request cancellation used a different request or workspace generation",
                    false,
                ));
            }
            return effects;
        }

        if self.pending.len() >= self.limits.max_pending_definitions {
            effects.push(Self::usage_at_position_error_effect(
                key,
                "server-busy",
                "symbol-server pending request limit is reached",
                true,
            ));
            return effects;
        }

        let cancellation_token = self.parent_cancellation_token.child_token();
        self.pending.insert(
            key.request_id,
            PendingRequest {
                key,
                kind: SymbolServerRequestKind::UsageAtPosition,
                cancellation_token: cancellation_token.clone(),
                terminal_sent: false,
            },
        );
        effects.push(SymbolServerEffect::StartUsageAtPosition {
            request: Box::new(request),
            cancellation_token,
        });
        effects
    }

    pub(super) fn usage_at_position_error_effect(
        key: SymbolServerRequestKey,
        code: impl Into<String>,
        message: impl Into<String>,
        retryable: bool,
    ) -> SymbolServerEffect {
        SymbolServerEffect::send(SymbolServerFrame::UsageAtPositionFailed {
            schema: SYMBOL_SERVER_USAGE_AT_POSITION_SCHEMA.to_owned(),
            error: SymbolServerUsageAtPositionErrorOutput {
                request_id: key.request_id,
                request_generation: key.request_generation,
                workspace_generation: key.workspace_generation,
                code: code.into(),
                message: message.into(),
                retryable,
            },
        })
    }

    pub(super) fn usage_at_position_cancelled_effect(
        key: SymbolServerRequestKey,
        reason: impl Into<String>,
    ) -> SymbolServerEffect {
        SymbolServerEffect::send(SymbolServerFrame::UsageAtPositionCancelled {
            schema: SYMBOL_SERVER_USAGE_AT_POSITION_SCHEMA.to_owned(),
            cancellation: SymbolServerUsageAtPositionCancelledOutput {
                request_id: key.request_id,
                request_generation: key.request_generation,
                workspace_generation: key.workspace_generation,
                reason: reason.into(),
            },
        })
    }
}

fn usage_at_position_result_matches_key(
    result: &UsageAtPositionResult,
    key: SymbolServerRequestKey,
) -> bool {
    result.schema == USAGE_AT_POSITION_RESULT_SCHEMA
        && result.request_id == key.request_id
        && result.request_generation == key.request_generation
        && result.workspace_generation == key.workspace_generation
}
