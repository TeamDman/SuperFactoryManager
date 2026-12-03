use super::super::SYMBOL_SERVER_ERROR_SCHEMA;
use super::super::SYMBOL_SERVER_HELLO_SCHEMA;
use super::super::SYMBOL_SERVER_PING_SCHEMA;
use super::super::SYMBOL_SERVER_PROTOCOL_SCHEMA;
use super::super::SymbolServerCapability;
use super::super::SymbolServerClientFrame;
use super::super::SymbolServerClientHello;
use super::super::SymbolServerErrorDisposition;
use super::super::SymbolServerErrorOutput;
use super::super::SymbolServerFrame;
use super::super::SymbolServerHelloOutput;
use super::super::SymbolServerWorkspaceOutput;
use super::pending_request::PendingRequest;
use super::pre_cancelled_request::PreCancelledRequest;
use super::symbol_server_configuration_error::SymbolServerConfigurationError;
use super::symbol_server_effect::SymbolServerEffect;
use super::symbol_server_identity::SymbolServerIdentity;
use super::symbol_server_limits::SymbolServerLimits;
use super::symbol_server_phase::SymbolServerPhase;
use super::symbol_server_request_key::SymbolServerRequestKey;
use super::symbol_server_request_kind::SymbolServerRequestKind;
use crate::cancellation::CancellationToken;
use std::collections::BTreeMap;

mod cancellation;
mod definition;
mod java_interaction_map;
mod request_routing;
mod usage_at_position;

pub(super) const JAVA_INTERACTION_MAP_FRAME_ENVELOPE_RESERVE_BYTES: usize = 512;

/// Pure lifecycle coordinator for one symbol-server connection.
///
/// The state machine owns no threads or I/O. Callers execute its typed start
/// effects and feed eventual completions back through the matching finish
/// method.
pub struct SymbolServerState {
    identity: SymbolServerIdentity,
    limits: SymbolServerLimits,
    parent_cancellation_token: CancellationToken,
    phase: SymbolServerPhase,
    workspace: SymbolServerWorkspaceOutput,
    highest_request_id: Option<u64>,
    negotiated_max_frame_bytes: usize,
    negotiated_capabilities: Vec<SymbolServerCapability>,
    pending: BTreeMap<u64, PendingRequest>,
    pre_cancelled: BTreeMap<u64, PreCancelledRequest>,
    send_shutdown_ack_after_drain: bool,
}

impl SymbolServerState {
    /// Construct a disconnected worker state with validated hard limits.
    ///
    /// # Errors
    ///
    /// Returns an error for blank identity fields or zero/unrepresentable limits.
    pub fn new(
        identity: SymbolServerIdentity,
        workspace: SymbolServerWorkspaceOutput,
        limits: SymbolServerLimits,
        parent_cancellation_token: CancellationToken,
    ) -> Result<Self, SymbolServerConfigurationError> {
        if identity.server_name.trim().is_empty() {
            return Err(SymbolServerConfigurationError::BlankServerName);
        }
        if identity.server_version.trim().is_empty() {
            return Err(SymbolServerConfigurationError::BlankServerVersion);
        }
        if limits.max_frame_bytes == 0 {
            return Err(SymbolServerConfigurationError::ZeroMaximumFrameBytes);
        }
        if u32::try_from(limits.max_frame_bytes).is_err() {
            return Err(SymbolServerConfigurationError::FrameMaximumExceedsU32);
        }
        if limits.max_pending_definitions == 0 {
            return Err(SymbolServerConfigurationError::ZeroMaximumPendingDefinitions);
        }
        if limits.max_pre_cancelled_requests == 0 {
            return Err(SymbolServerConfigurationError::ZeroMaximumPreCancelledRequests);
        }
        workspace
            .validate()
            .map_err(|_validation_error| SymbolServerConfigurationError::InvalidWorkspace)?;
        Ok(Self {
            identity,
            limits,
            parent_cancellation_token,
            phase: SymbolServerPhase::AwaitingHello,
            workspace,
            highest_request_id: None,
            negotiated_max_frame_bytes: limits.max_frame_bytes,
            negotiated_capabilities: Vec::new(),
            pending: BTreeMap::new(),
            pre_cancelled: BTreeMap::new(),
            send_shutdown_ack_after_drain: false,
        })
    }

    #[must_use]
    pub const fn phase(&self) -> SymbolServerPhase {
        self.phase
    }

    #[must_use]
    pub fn pending_definition_count(&self) -> usize {
        self.pending
            .values()
            .filter(|pending| pending.kind == SymbolServerRequestKind::Definition)
            .count()
    }

    #[must_use]
    pub fn pending_request_count(&self) -> usize {
        self.pending.len()
    }

    #[must_use]
    pub const fn negotiated_max_frame_bytes(&self) -> usize {
        self.negotiated_max_frame_bytes
    }

    #[must_use]
    pub const fn served_workspace(&self) -> &SymbolServerWorkspaceOutput {
        &self.workspace
    }

    /// Accept one decoded client frame and return deterministic I/O/engine effects.
    #[must_use]
    pub fn handle_frame(&mut self, frame: SymbolServerClientFrame) -> Vec<SymbolServerEffect> {
        if self.phase == SymbolServerPhase::Closed {
            return Vec::new();
        }
        if let Err(error) = frame.validate_schema() {
            return self.fatal_protocol_error("schema-mismatch", error.to_string());
        }
        match self.phase {
            SymbolServerPhase::AwaitingHello => match frame {
                SymbolServerClientFrame::Hello { hello, .. } => self.handle_hello(&hello),
                _ => self.fatal_protocol_error(
                    "hello-required",
                    "symbol-server hello must be the first client frame",
                ),
            },
            SymbolServerPhase::Ready => match frame {
                SymbolServerClientFrame::Hello { .. } => self.fatal_protocol_error(
                    "duplicate-hello",
                    "symbol-server hello may only be sent once",
                ),
                SymbolServerClientFrame::Definition { request, .. } => {
                    self.handle_definition(*request)
                }
                SymbolServerClientFrame::UsageAtPosition { request, .. } => {
                    self.handle_usage_at_position(*request)
                }
                SymbolServerClientFrame::JavaInteractionMap { request, .. } => {
                    self.handle_java_interaction_map(*request)
                }
                SymbolServerClientFrame::Cancel {
                    request_id,
                    request_generation,
                    workspace_generation,
                    reason,
                    ..
                } => self.handle_cancel(
                    SymbolServerRequestKey {
                        request_id,
                        request_generation,
                        workspace_generation,
                    },
                    reason,
                ),
                SymbolServerClientFrame::WorkspaceGeneration {
                    workspace_generation,
                    ..
                } => self.handle_workspace_generation(workspace_generation),
                SymbolServerClientFrame::Ping { nonce, .. } => {
                    vec![SymbolServerEffect::send(SymbolServerFrame::Pong {
                        schema: SYMBOL_SERVER_PING_SCHEMA.to_owned(),
                        nonce,
                    })]
                }
                SymbolServerClientFrame::Shutdown { reason, .. } => {
                    self.begin_drain(reason, true, true)
                }
            },
            SymbolServerPhase::Draining => vec![Self::protocol_error_effect(
                "server-shutting-down",
                "symbol-server is draining active requests",
                SymbolServerErrorDisposition::Request,
                None,
                None,
            )],
            SymbolServerPhase::Closed => Vec::new(),
        }
    }

    /// Notify the state machine that the peer closed stdin.
    ///
    /// No response frames are emitted because no peer remains to consume them.
    #[must_use]
    pub fn handle_eof(&mut self) -> Vec<SymbolServerEffect> {
        if matches!(
            self.phase,
            SymbolServerPhase::Draining | SymbolServerPhase::Closed
        ) {
            return Vec::new();
        }
        self.begin_drain("symbol-server client reached EOF", false, false)
    }

    /// Convert a framing/decoding failure into one typed fatal response and
    /// begin cancelling active work.
    #[must_use]
    pub fn handle_transport_failure(
        &mut self,
        message: impl Into<String>,
    ) -> Vec<SymbolServerEffect> {
        if self.phase == SymbolServerPhase::Closed {
            return Vec::new();
        }
        self.fatal_protocol_error("invalid-frame", message)
    }

    /// Begin host-initiated shutdown, such as Ctrl+C, without promising a
    /// protocol acknowledgement to a client which may no longer be readable.
    #[must_use]
    pub fn handle_host_shutdown(&mut self, reason: impl Into<String>) -> Vec<SymbolServerEffect> {
        self.begin_drain(reason, false, false)
    }

    fn handle_hello(&mut self, hello: &SymbolServerClientHello) -> Vec<SymbolServerEffect> {
        if hello.protocol_schema != SYMBOL_SERVER_PROTOCOL_SCHEMA {
            return self.fatal_protocol_error(
                "protocol-schema-mismatch",
                format!(
                    "client protocol `{}` does not match `{SYMBOL_SERVER_PROTOCOL_SCHEMA}`",
                    hello.protocol_schema
                ),
            );
        }
        if hello.client_name.trim().is_empty() || hello.client_version.trim().is_empty() {
            return self.fatal_protocol_error(
                "invalid-client-identity",
                "symbol-server client name and version must not be blank",
            );
        }
        if !hello
            .capabilities
            .contains(&SymbolServerCapability::DefinitionAtPosition)
        {
            return self.fatal_protocol_error(
                "missing-definition-capability",
                "symbol-server client did not advertise definition-at-position",
            );
        }
        let Ok(client_maximum) = usize::try_from(hello.max_frame_bytes) else {
            return self.fatal_protocol_error(
                "invalid-frame-maximum",
                "client maximum frame bytes does not fit this platform",
            );
        };
        if client_maximum == 0 {
            return self.fatal_protocol_error(
                "invalid-frame-maximum",
                "client maximum frame bytes must be positive",
            );
        }
        self.negotiated_max_frame_bytes = self.limits.max_frame_bytes.min(client_maximum);
        self.negotiated_capabilities = SymbolServerCapability::all()
            .into_iter()
            .filter(|capability| hello.capabilities.contains(capability))
            .collect();
        self.phase = SymbolServerPhase::Ready;
        vec![SymbolServerEffect::send(SymbolServerFrame::Hello {
            schema: SYMBOL_SERVER_HELLO_SCHEMA.to_owned(),
            hello: SymbolServerHelloOutput {
                protocol_schema: SYMBOL_SERVER_PROTOCOL_SCHEMA.to_owned(),
                server_name: self.identity.server_name.clone(),
                server_version: self.identity.server_version.clone(),
                capabilities: self.negotiated_capabilities.clone(),
                max_frame_bytes: self.negotiated_max_frame_bytes as u64,
                max_pending_definitions: self.limits.max_pending_definitions as u64,
                workspace: self.workspace.clone(),
            },
        })]
    }

    fn fatal_protocol_error(
        &mut self,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Vec<SymbolServerEffect> {
        let mut effects = vec![Self::protocol_error_effect(
            code,
            message,
            SymbolServerErrorDisposition::Fatal,
            None,
            None,
        )];
        effects.extend(self.begin_drain(
            "symbol request cancelled by fatal protocol error",
            false,
            true,
        ));
        effects
    }

    pub(super) fn protocol_error_effect(
        code: impl Into<String>,
        message: impl Into<String>,
        disposition: SymbolServerErrorDisposition,
        request_id: Option<u64>,
        request_generation: Option<u64>,
    ) -> SymbolServerEffect {
        SymbolServerEffect::send(SymbolServerFrame::Error {
            schema: SYMBOL_SERVER_ERROR_SCHEMA.to_owned(),
            error: SymbolServerErrorOutput {
                code: code.into(),
                message: message.into(),
                disposition,
                request_id,
                request_generation,
            },
        })
    }
}
