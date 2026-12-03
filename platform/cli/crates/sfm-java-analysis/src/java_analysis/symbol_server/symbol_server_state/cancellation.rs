use super::super::super::SYMBOL_SERVER_CANCEL_SCHEMA;
use super::super::super::SYMBOL_SERVER_SHUTDOWN_SCHEMA;
use super::super::super::SYMBOL_SERVER_WORKSPACE_GENERATION_SCHEMA;
use super::super::super::SymbolServerCancellationOutput;
use super::super::super::SymbolServerCancellationStatus;
use super::super::super::SymbolServerErrorDisposition;
use super::super::super::SymbolServerFrame;
use super::super::super::SymbolServerWorkspaceGenerationOutput;
use super::super::pending_request::PendingRequest;
use super::super::pre_cancelled_request::PreCancelledRequest;
use super::super::symbol_server_effect::SymbolServerEffect;
use super::super::symbol_server_phase::SymbolServerPhase;
use super::super::symbol_server_request_key::SymbolServerRequestKey;
use super::super::symbol_server_request_kind::SymbolServerRequestKind;
use super::SymbolServerState;

impl SymbolServerState {
    pub(super) fn handle_cancel(
        &mut self,
        key: SymbolServerRequestKey,
        reason: String,
    ) -> Vec<SymbolServerEffect> {
        if self.workspace.request_workspace.workspace_generation != key.workspace_generation {
            return vec![Self::cancellation_ack_effect(
                key,
                SymbolServerCancellationStatus::StaleGeneration,
            )];
        }
        if let Some(pending) = self.pending.get_mut(&key.request_id) {
            if pending.key != key {
                return vec![Self::cancellation_ack_effect(
                    key,
                    SymbolServerCancellationStatus::StaleGeneration,
                )];
            }
            if pending.terminal_sent {
                return vec![Self::cancellation_ack_effect(
                    key,
                    SymbolServerCancellationStatus::AlreadyTerminal,
                )];
            }
            let reason = if reason.trim().is_empty() {
                match pending.kind {
                    SymbolServerRequestKind::Definition => {
                        "definition request cancelled by client".to_owned()
                    }
                    SymbolServerRequestKind::UsageAtPosition => {
                        "usage-at-position request cancelled by client".to_owned()
                    }
                    SymbolServerRequestKind::JavaInteractionMap => {
                        "Java interaction-map request cancelled by client".to_owned()
                    }
                }
            } else {
                reason
            };
            let kind = pending.kind;
            pending.cancellation_token.request_cancel(reason.clone());
            pending.terminal_sent = true;
            return vec![
                Self::cancellation_ack_effect(
                    key,
                    SymbolServerCancellationStatus::CancellationRequested,
                ),
                Self::request_cancelled_effect(kind, key, reason),
            ];
        }
        if self
            .highest_request_id
            .is_some_and(|highest| key.request_id <= highest)
        {
            return vec![Self::cancellation_ack_effect(
                key,
                SymbolServerCancellationStatus::AlreadyTerminal,
            )];
        }
        let reason = if reason.trim().is_empty() {
            "symbol request cancelled by client".to_owned()
        } else {
            reason
        };
        if let Some(existing) = self.pre_cancelled.get(&key.request_id) {
            return vec![Self::cancellation_ack_effect(
                key,
                if existing.key == key {
                    SymbolServerCancellationStatus::RecordedBeforeRequest
                } else {
                    SymbolServerCancellationStatus::StaleGeneration
                },
            )];
        }
        if self.pre_cancelled.len() >= self.limits.max_pre_cancelled_requests {
            return vec![Self::cancellation_ack_effect(
                key,
                SymbolServerCancellationStatus::RejectedCapacity,
            )];
        }
        self.pre_cancelled
            .insert(key.request_id, PreCancelledRequest { key, reason });
        vec![Self::cancellation_ack_effect(
            key,
            SymbolServerCancellationStatus::RecordedBeforeRequest,
        )]
    }

    pub(super) fn handle_workspace_generation(
        &mut self,
        workspace_generation: u64,
    ) -> Vec<SymbolServerEffect> {
        let current = self.workspace.request_workspace.workspace_generation;
        if workspace_generation < current {
            return vec![Self::protocol_error_effect(
                "stale-workspace-generation",
                format!(
                    "workspace generation {workspace_generation} is older than current generation {current}"
                ),
                SymbolServerErrorDisposition::Request,
                None,
                None,
            )];
        }
        if workspace_generation == current {
            return vec![self.workspace_generation_effect(0)];
        }
        let cancelled = self
            .pending
            .values()
            .filter(|pending| !pending.terminal_sent)
            .count();
        let mut effects = self.cancel_pending_matching(
            "symbol request cancelled by workspace generation replacement",
            true,
            |_| true,
        );
        self.workspace.request_workspace.workspace_generation = workspace_generation;
        self.pre_cancelled.clear();
        effects.push(self.workspace_generation_effect(cancelled));
        effects
    }

    pub(super) fn begin_drain(
        &mut self,
        reason: impl Into<String>,
        send_shutdown_ack: bool,
        send_request_terminals: bool,
    ) -> Vec<SymbolServerEffect> {
        if self.phase == SymbolServerPhase::Closed {
            return Vec::new();
        }
        self.phase = SymbolServerPhase::Draining;
        self.send_shutdown_ack_after_drain = send_shutdown_ack;
        self.pre_cancelled.clear();
        let mut effects =
            self.cancel_pending_matching(reason.into(), send_request_terminals, |_| true);
        effects.extend(self.finish_drain_if_ready());
        effects
    }

    fn cancel_pending_matching(
        &mut self,
        reason: impl Into<String>,
        send_request_terminals: bool,
        predicate: impl Fn(&PendingRequest) -> bool,
    ) -> Vec<SymbolServerEffect> {
        let reason = reason.into();
        let mut cancelled = Vec::new();
        for pending in self.pending.values_mut() {
            if !pending.terminal_sent && predicate(pending) {
                pending.cancellation_token.request_cancel(reason.clone());
                pending.terminal_sent = true;
                if send_request_terminals {
                    cancelled.push((pending.kind, pending.key, reason.clone()));
                }
            }
        }
        cancelled
            .into_iter()
            .map(|(kind, key, cancellation_reason)| {
                Self::request_cancelled_effect(kind, key, cancellation_reason)
            })
            .collect()
    }

    pub(super) fn finish_drain_if_ready(&mut self) -> Vec<SymbolServerEffect> {
        if self.phase != SymbolServerPhase::Draining || !self.pending.is_empty() {
            return Vec::new();
        }
        self.phase = SymbolServerPhase::Closed;
        if self.send_shutdown_ack_after_drain {
            self.send_shutdown_ack_after_drain = false;
            vec![SymbolServerEffect::send(SymbolServerFrame::Shutdown {
                schema: SYMBOL_SERVER_SHUTDOWN_SCHEMA.to_owned(),
            })]
        } else {
            Vec::new()
        }
    }

    fn cancellation_ack_effect(
        key: SymbolServerRequestKey,
        status: SymbolServerCancellationStatus,
    ) -> SymbolServerEffect {
        SymbolServerEffect::send(SymbolServerFrame::Cancelled {
            schema: SYMBOL_SERVER_CANCEL_SCHEMA.to_owned(),
            cancellation: SymbolServerCancellationOutput {
                request_id: key.request_id,
                request_generation: key.request_generation,
                workspace_generation: key.workspace_generation,
                status,
            },
        })
    }

    fn workspace_generation_effect(&self, cancelled_requests: usize) -> SymbolServerEffect {
        SymbolServerEffect::send(SymbolServerFrame::WorkspaceGeneration {
            schema: SYMBOL_SERVER_WORKSPACE_GENERATION_SCHEMA.to_owned(),
            update: SymbolServerWorkspaceGenerationOutput {
                workspace: self.workspace.clone(),
                cancelled_requests: cancelled_requests as u64,
            },
        })
    }
}
