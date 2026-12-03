use super::super::super::DefinitionAtPositionRequest;
use super::super::super::DefinitionAtPositionResult;
use super::super::super::JavaInteractionMapRequest;
use super::super::super::JavaInteractionMapResult;
use super::super::super::SYMBOL_SERVER_PROTOCOL_SCHEMA;
use super::super::super::SymbolServerCapability;
use super::super::super::SymbolServerClientFrame;
use super::super::super::SymbolServerClientHello;
use super::super::super::SymbolServerFrame;
use super::super::super::SymbolServerHelloOutput;
use super::super::super::SymbolServerWorkspaceOutput;
use super::super::super::SymbolServerWorkspaceRootOutput;
use super::super::super::UsageAtPositionRequest;
use super::super::super::UsageAtPositionResult;
use super::super::symbol_server_effect::SymbolServerEffect;
use super::super::symbol_server_identity::SymbolServerIdentity;
use super::super::symbol_server_limits::SymbolServerLimits;
use super::super::symbol_server_phase::SymbolServerPhase;
use super::super::symbol_server_state::SymbolServerState;
use crate::cancellation::CancellationToken;
use crate::java_analysis::DefinitionDocumentInput;
use crate::java_analysis::DefinitionTextPositionInput;
use crate::java_analysis::DefinitionWorkspaceIdentityInput;
use crate::java_analysis::JavaAnalysisContextOutput;
use crate::java_analysis::JavaClasspathMode;
use crate::java_analysis::JavaSourceRootKind;
use crate::java_analysis::JavaSourceRootOutput;
use crate::java_analysis::blake3_content_hash;

pub(super) fn served_workspace(workspace_generation: u64) -> SymbolServerWorkspaceOutput {
    SymbolServerWorkspaceOutput {
        request_workspace: DefinitionWorkspaceIdentityInput {
            branch: "1.19.2".to_owned(),
            classpath_mode: JavaClasspathMode::Isolated,
            source_roots: vec![JavaSourceRootOutput {
                id: "custom-0".to_owned(),
                source_set: "custom".to_owned(),
                path: "source".to_owned(),
                kind: JavaSourceRootKind::Custom,
                exists: true,
            }],
            classpath_fingerprint: "blake3:workspace".to_owned(),
            dependency_index_identity: None,
            workspace_fingerprint: concat!(
                "blake3:",
                "0000000000000000000000000000000000000000000000000000000000000000"
            )
            .to_owned(),
            workspace_generation,
        },
        roots: vec![SymbolServerWorkspaceRootOutput {
            canonical_absolute_path: "C:/workspace/source".to_owned(),
            root_id: "custom-0".to_owned(),
            source_set: "custom".to_owned(),
            report_root_path: "source".to_owned(),
        }],
        dependency_source_roots: Vec::new(),
        managed_source_roots: Vec::new(),
    }
}

pub(super) fn state(maximum_pending: usize) -> SymbolServerState {
    SymbolServerState::new(
        SymbolServerIdentity {
            server_name: "sfm-propagate-changes".to_owned(),
            server_version: "test".to_owned(),
        },
        served_workspace(7),
        SymbolServerLimits {
            max_pending_definitions: maximum_pending,
            ..SymbolServerLimits::default()
        },
        CancellationToken::new(),
    )
    .expect("valid server state")
}

fn hello() -> SymbolServerClientFrame {
    SymbolServerClientFrame::hello(SymbolServerClientHello {
        protocol_schema: SYMBOL_SERVER_PROTOCOL_SCHEMA.to_owned(),
        client_name: "test-client".to_owned(),
        client_version: "1".to_owned(),
        capabilities: SymbolServerCapability::all().to_vec(),
        max_frame_bytes: 4096,
    })
}

pub(super) fn request(
    request_id: u64,
    request_generation: u64,
    workspace_generation: u64,
) -> DefinitionAtPositionRequest {
    let text = "package example; class A {}\n";
    let source_root = JavaSourceRootOutput {
        id: "custom-0".to_owned(),
        source_set: "custom".to_owned(),
        path: "source".to_owned(),
        kind: JavaSourceRootKind::Custom,
        exists: true,
    };
    DefinitionAtPositionRequest::new(
        request_id,
        request_generation,
        DefinitionWorkspaceIdentityInput {
            branch: "1.19.2".to_owned(),
            classpath_mode: JavaClasspathMode::Isolated,
            source_roots: vec![source_root],
            classpath_fingerprint: "blake3:workspace".to_owned(),
            dependency_index_identity: None,
            workspace_fingerprint: concat!(
                "blake3:",
                "0000000000000000000000000000000000000000000000000000000000000000"
            )
            .to_owned(),
            workspace_generation,
        },
        DefinitionDocumentInput {
            address: "file://source/example/A.java".to_owned(),
            root_id: "custom-0".to_owned(),
            root_relative_path: "example/A.java".to_owned(),
            report_path: "source/example/A.java".to_owned(),
            source_set: "custom".to_owned(),
            text: text.to_owned(),
            content_hash: blake3_content_hash(text),
            disk_content_hash: None,
        },
        DefinitionTextPositionInput::from_line_column(text, 1, 24).expect("fixture position"),
    )
}

pub(super) fn result(request: &DefinitionAtPositionRequest) -> DefinitionAtPositionResult {
    DefinitionAtPositionResult::invalid_request(
        request,
        JavaAnalysisContextOutput {
            branch: "1.19.2".to_owned(),
            minecraft_version: "1.19.2".to_owned(),
            java_release: "17".to_owned(),
            jdk: "fixture".to_owned(),
            source_roots: request.workspace.source_roots.clone(),
            source_sets: Vec::new(),
            source_exclusions: Vec::new(),
            classpath_mode: request.workspace.classpath_mode,
            classpath_fingerprint: request.workspace.classpath_fingerprint.clone(),
            parser_fingerprint: "fixture-parser".to_owned(),
            index_fingerprint: "fixture-index".to_owned(),
        },
        "fixture result",
    )
}

pub(super) fn usage_request(
    request_id: u64,
    request_generation: u64,
    workspace_generation: u64,
) -> UsageAtPositionRequest {
    let request = request(request_id, request_generation, workspace_generation);
    UsageAtPositionRequest::new(
        request.request_id,
        request.request_generation,
        request.workspace,
        request.document,
        request.position,
    )
}

pub(super) fn usage_result(request: &UsageAtPositionRequest) -> UsageAtPositionResult {
    UsageAtPositionResult::from_definition(result(&request.as_definition_request()))
}

pub(super) fn interaction_map_request(
    request_id: u64,
    request_generation: u64,
    workspace_generation: u64,
) -> JavaInteractionMapRequest {
    let request = request(request_id, request_generation, workspace_generation);
    JavaInteractionMapRequest::new(
        request.request_id,
        request.request_generation,
        request.workspace,
        request.document,
    )
}

pub(super) fn interaction_map_result(
    request: &JavaInteractionMapRequest,
) -> JavaInteractionMapResult {
    JavaInteractionMapResult::invalid_request(request, "fixture interaction map")
}

pub(super) fn handshake(state: &mut SymbolServerState, workspace_generation: u64) {
    let effects = state.handle_frame(hello());
    assert_eq!(effects.len(), 1);
    assert!(matches!(
        sent_frame(&effects[0]),
        Some(SymbolServerFrame::Hello {
            hello: SymbolServerHelloOutput {
                workspace: SymbolServerWorkspaceOutput {
                    request_workspace: DefinitionWorkspaceIdentityInput {
                        workspace_generation: actual_generation,
                        ..
                    },
                    ..
                },
                ..
            },
            ..
        }) if *actual_generation == workspace_generation
    ));
    assert_eq!(state.phase(), SymbolServerPhase::Ready);
    assert_eq!(state.negotiated_max_frame_bytes(), 4096);
}

pub(super) fn started(
    effects: &[SymbolServerEffect],
) -> Option<(DefinitionAtPositionRequest, CancellationToken)> {
    effects.iter().find_map(|effect| match effect {
        SymbolServerEffect::StartDefinition {
            request,
            cancellation_token,
        } => Some((request.as_ref().clone(), cancellation_token.clone())),
        SymbolServerEffect::Send(_)
        | SymbolServerEffect::StartUsageAtPosition { .. }
        | SymbolServerEffect::StartJavaInteractionMap { .. } => None,
    })
}

pub(super) fn started_usage_at_position(
    effects: &[SymbolServerEffect],
) -> Option<(UsageAtPositionRequest, CancellationToken)> {
    effects.iter().find_map(|effect| match effect {
        SymbolServerEffect::StartUsageAtPosition {
            request,
            cancellation_token,
        } => Some((request.as_ref().clone(), cancellation_token.clone())),
        SymbolServerEffect::Send(_)
        | SymbolServerEffect::StartDefinition { .. }
        | SymbolServerEffect::StartJavaInteractionMap { .. } => None,
    })
}

pub(super) fn started_interaction_map(
    effects: &[SymbolServerEffect],
) -> Option<(JavaInteractionMapRequest, CancellationToken)> {
    effects.iter().find_map(|effect| match effect {
        SymbolServerEffect::StartJavaInteractionMap {
            request,
            cancellation_token,
        } => Some((request.as_ref().clone(), cancellation_token.clone())),
        SymbolServerEffect::Send(_)
        | SymbolServerEffect::StartDefinition { .. }
        | SymbolServerEffect::StartUsageAtPosition { .. } => None,
    })
}

pub(super) fn sent_frame(effect: &SymbolServerEffect) -> Option<&SymbolServerFrame> {
    match effect {
        SymbolServerEffect::Send(frame) => Some(frame.as_ref()),
        SymbolServerEffect::StartDefinition { .. }
        | SymbolServerEffect::StartUsageAtPosition { .. }
        | SymbolServerEffect::StartJavaInteractionMap { .. } => None,
    }
}

pub(super) fn terminal_count(effects: &[SymbolServerEffect], request_id: u64) -> usize {
    effects
        .iter()
        .filter(|effect| match sent_frame(effect) {
            Some(SymbolServerFrame::DefinitionResult { result, .. }) => {
                result.request_id == request_id
            }
            Some(SymbolServerFrame::DefinitionCancelled { cancellation, .. }) => {
                cancellation.request_id == request_id
            }
            Some(SymbolServerFrame::DefinitionFailed { error, .. }) => {
                error.request_id == request_id
            }
            Some(SymbolServerFrame::UsageAtPositionResult { result, .. }) => {
                result.request_id == request_id
            }
            Some(SymbolServerFrame::UsageAtPositionCancelled { cancellation, .. }) => {
                cancellation.request_id == request_id
            }
            Some(SymbolServerFrame::UsageAtPositionFailed { error, .. }) => {
                error.request_id == request_id
            }
            Some(SymbolServerFrame::JavaInteractionMapResult { result, .. }) => {
                result.request_id == request_id
            }
            Some(SymbolServerFrame::JavaInteractionMapCancelled { cancellation, .. }) => {
                cancellation.request_id == request_id
            }
            Some(SymbolServerFrame::JavaInteractionMapFailed { error, .. }) => {
                error.request_id == request_id
            }
            _ => false,
        })
        .count()
}
