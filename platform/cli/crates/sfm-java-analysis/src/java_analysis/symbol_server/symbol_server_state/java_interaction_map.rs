use super::super::super::JAVA_INTERACTION_MAP_SCHEMA;
use super::super::super::JavaInteractionMapRequest;
use super::super::super::JavaInteractionMapResult;
use super::super::super::SYMBOL_SERVER_JAVA_INTERACTION_MAP_SCHEMA;
use super::super::super::SymbolServerCapability;
use super::super::super::SymbolServerFrame;
use super::super::super::SymbolServerJavaInteractionMapCancelledOutput;
use super::super::super::SymbolServerJavaInteractionMapErrorOutput;
use super::super::pending_request::PendingRequest;
use super::super::symbol_server_effect::SymbolServerEffect;
use super::super::symbol_server_engine_error::SymbolServerEngineError;
use super::super::symbol_server_request_key::SymbolServerRequestKey;
use super::super::symbol_server_request_kind::SymbolServerRequestKind;
use super::JAVA_INTERACTION_MAP_FRAME_ENVELOPE_RESERVE_BYTES;
use super::SymbolServerState;

impl SymbolServerState {
    /// Finish a previously emitted Java interaction-map effect.
    ///
    /// Late completions after cancellation are consumed without a second
    /// terminal response.
    #[must_use]
    pub fn finish_java_interaction_map(
        &mut self,
        key: SymbolServerRequestKey,
        completion: Result<JavaInteractionMapResult, SymbolServerEngineError>,
    ) -> Vec<SymbolServerEffect> {
        let Some(pending) = self.pending.remove(&key.request_id) else {
            return Vec::new();
        };
        if pending.key != key || pending.kind != SymbolServerRequestKind::JavaInteractionMap {
            self.pending.insert(pending.key.request_id, pending);
            return self.fatal_protocol_error(
                "engine-completion-key-mismatch",
                "Java interaction-map engine completion identity did not match its pending request",
            );
        }
        let mut effects = Vec::new();
        if !pending.terminal_sent {
            match completion {
                Ok(result) if java_interaction_map_result_matches_key(&result, key) => {
                    effects.push(SymbolServerEffect::send(
                        SymbolServerFrame::JavaInteractionMapResult {
                            schema: SYMBOL_SERVER_JAVA_INTERACTION_MAP_SCHEMA.to_owned(),
                            result: Box::new(result),
                        },
                    ));
                }
                Ok(_) => {
                    effects.push(Self::java_interaction_map_error_effect(
                        key,
                        "engine-result-identity-mismatch",
                        "Java interaction-map engine returned a result for a different request",
                        false,
                    ));
                    effects.extend(self.fatal_protocol_error(
                        "engine-result-identity-mismatch",
                        "Java interaction-map engine returned a result for a different request",
                    ));
                }
                Err(error) => effects.push(Self::java_interaction_map_error_effect(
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

    pub(super) fn handle_java_interaction_map(
        &mut self,
        mut request: JavaInteractionMapRequest,
    ) -> Vec<SymbolServerEffect> {
        let key = SymbolServerRequestKey::from(&request);
        if !self
            .negotiated_capabilities
            .contains(&SymbolServerCapability::JavaInteractionMap)
        {
            return vec![Self::java_interaction_map_error_effect(
                key,
                "capability-not-negotiated",
                "Java interaction-map was not negotiated during the symbol-server handshake",
                false,
            )];
        }
        if let Some(rejection) = self.request_identity_rejection(
            key,
            &request.workspace,
            request.validate(),
            SymbolServerRequestKind::JavaInteractionMap,
        ) {
            return vec![rejection];
        }

        let payload_budget = self
            .negotiated_max_frame_bytes
            .saturating_sub(JAVA_INTERACTION_MAP_FRAME_ENVELOPE_RESERVE_BYTES);
        if payload_budget == 0 {
            return vec![Self::java_interaction_map_error_effect(
                key,
                "frame-budget-too-small",
                "Negotiated symbol-server frame size cannot contain a Java interaction-map envelope",
                false,
            )];
        }
        request.window.max_encoded_bytes = request
            .window
            .max_encoded_bytes
            .min(u64::try_from(payload_budget).unwrap_or(u64::MAX));

        let mut effects = Vec::new();
        if let Some(pre_cancelled) = self.pre_cancelled.remove(&key.request_id) {
            if pre_cancelled.key == key {
                effects.push(Self::java_interaction_map_cancelled_effect(
                    key,
                    pre_cancelled.reason,
                ));
            } else {
                effects.push(Self::java_interaction_map_error_effect(
                    key,
                    "stale-cancellation-generation",
                    "a pre-request cancellation used a different request or workspace generation",
                    false,
                ));
            }
            return effects;
        }

        if self.pending.len() >= self.limits.max_pending_definitions {
            effects.push(Self::java_interaction_map_error_effect(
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
                kind: SymbolServerRequestKind::JavaInteractionMap,
                cancellation_token: cancellation_token.clone(),
                terminal_sent: false,
            },
        );
        effects.push(SymbolServerEffect::StartJavaInteractionMap {
            request: Box::new(request),
            cancellation_token,
        });
        effects
    }

    pub(super) fn java_interaction_map_error_effect(
        key: SymbolServerRequestKey,
        code: impl Into<String>,
        message: impl Into<String>,
        retryable: bool,
    ) -> SymbolServerEffect {
        SymbolServerEffect::send(SymbolServerFrame::JavaInteractionMapFailed {
            schema: SYMBOL_SERVER_JAVA_INTERACTION_MAP_SCHEMA.to_owned(),
            error: SymbolServerJavaInteractionMapErrorOutput {
                request_id: key.request_id,
                request_generation: key.request_generation,
                workspace_generation: key.workspace_generation,
                code: code.into(),
                message: message.into(),
                retryable,
            },
        })
    }

    pub(super) fn java_interaction_map_cancelled_effect(
        key: SymbolServerRequestKey,
        reason: impl Into<String>,
    ) -> SymbolServerEffect {
        SymbolServerEffect::send(SymbolServerFrame::JavaInteractionMapCancelled {
            schema: SYMBOL_SERVER_JAVA_INTERACTION_MAP_SCHEMA.to_owned(),
            cancellation: SymbolServerJavaInteractionMapCancelledOutput {
                request_id: key.request_id,
                request_generation: key.request_generation,
                workspace_generation: key.workspace_generation,
                reason: reason.into(),
            },
        })
    }
}

fn java_interaction_map_result_matches_key(
    result: &JavaInteractionMapResult,
    key: SymbolServerRequestKey,
) -> bool {
    result.schema == JAVA_INTERACTION_MAP_SCHEMA
        && result.request_id == key.request_id
        && result.request_generation == key.request_generation
        && result.workspace_generation == key.workspace_generation
}
