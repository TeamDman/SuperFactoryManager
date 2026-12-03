use super::super::super::SymbolServerClientFrame;
use super::super::super::SymbolServerFrame;
use super::super::super::SymbolServerWorkspaceGenerationOutput;
use super::super::super::SymbolServerWorkspaceOutput;
use super::super::symbol_server_phase::SymbolServerPhase;
use super::super::symbol_server_request_key::SymbolServerRequestKey;
use super::fixtures::handshake;
use super::fixtures::request;
use super::fixtures::result;
use super::fixtures::sent_frame;
use super::fixtures::started;
use super::fixtures::started_usage_at_position;
use super::fixtures::state;
use super::fixtures::terminal_count;
use super::fixtures::usage_request;
use super::fixtures::usage_result;
use crate::java_analysis::DefinitionWorkspaceIdentityInput;

#[test]
fn workspace_generation_update_cancels_old_work_and_rejects_old_snapshot() {
    let mut state = state(3);
    handshake(&mut state, 7);
    let old = request(1, 1, 7);
    let old_key = SymbolServerRequestKey::from(&old);
    let (_, token) = started(&state.handle_frame(SymbolServerClientFrame::definition(old.clone())))
        .expect("old start");

    let update = state.handle_frame(SymbolServerClientFrame::workspace_generation(8));
    let late = state.finish_definition(old_key, Ok(result(&old)));
    let stale_effects = state.handle_frame(SymbolServerClientFrame::definition(request(2, 2, 7)));

    assert!(token.is_cancelled());
    assert_eq!(terminal_count(&update, 1), 1);
    assert!(update.iter().any(|effect| matches!(
        sent_frame(effect),
        Some(SymbolServerFrame::WorkspaceGeneration {
            update: SymbolServerWorkspaceGenerationOutput {
                workspace: SymbolServerWorkspaceOutput {
                    request_workspace: DefinitionWorkspaceIdentityInput {
                        workspace_generation: 8,
                        ..
                    },
                    ..
                },
                cancelled_requests: 1
            },
            ..
        })
    )));
    assert_eq!(terminal_count(&late, 1), 0);
    assert_eq!(terminal_count(&stale_effects, 2), 1);
}

#[test]
fn workspace_generation_replacement_cancels_mixed_requests_by_terminal_kind() {
    let mut state = state(3);
    handshake(&mut state, 7);
    let definition = request(1, 1, 7);
    let usage = usage_request(2, 1, 7);
    let definition_key = SymbolServerRequestKey::from(&definition);
    let usage_key = SymbolServerRequestKey::from(&usage);
    let (_, definition_token) =
        started(&state.handle_frame(SymbolServerClientFrame::definition(definition.clone())))
            .expect("definition start");
    let (_, usage_token) = started_usage_at_position(
        &state.handle_frame(SymbolServerClientFrame::usage_at_position(usage.clone())),
    )
    .expect("usage start");

    let update = state.handle_frame(SymbolServerClientFrame::workspace_generation(8));

    assert!(definition_token.is_cancelled());
    assert!(usage_token.is_cancelled());
    assert!(update.iter().any(|effect| matches!(
        sent_frame(effect),
        Some(SymbolServerFrame::DefinitionCancelled { cancellation, .. })
            if cancellation.request_id == 1
    )));
    assert!(update.iter().any(|effect| matches!(
        sent_frame(effect),
        Some(SymbolServerFrame::UsageAtPositionCancelled { cancellation, .. })
            if cancellation.request_id == 2
    )));
    assert!(update.iter().any(|effect| matches!(
        sent_frame(effect),
        Some(SymbolServerFrame::WorkspaceGeneration {
            update: SymbolServerWorkspaceGenerationOutput {
                cancelled_requests: 2,
                ..
            },
            ..
        })
    )));
    assert!(
        state
            .finish_usage_at_position(usage_key, Ok(usage_result(&usage)))
            .is_empty()
    );
    assert!(
        state
            .finish_definition(definition_key, Ok(result(&definition)))
            .is_empty()
    );
    assert_eq!(state.pending_request_count(), 0);
}

#[test]
fn shutdown_waits_for_cancelled_engine_before_acknowledging() {
    let mut state = state(2);
    handshake(&mut state, 7);
    let request = request(1, 1, 7);
    let key = SymbolServerRequestKey::from(&request);
    let (_, token) =
        started(&state.handle_frame(SymbolServerClientFrame::definition(request.clone())))
            .expect("start");

    let shutdown = state.handle_frame(SymbolServerClientFrame::shutdown("test complete"));
    assert!(token.is_cancelled());
    assert_eq!(state.phase(), SymbolServerPhase::Draining);
    assert_eq!(terminal_count(&shutdown, 1), 1);
    assert!(
        !shutdown
            .iter()
            .any(|effect| matches!(sent_frame(effect), Some(SymbolServerFrame::Shutdown { .. })))
    );

    let drained = state.finish_definition(key, Ok(result(&request)));
    assert_eq!(drained.len(), 1);
    assert!(matches!(
        sent_frame(&drained[0]),
        Some(SymbolServerFrame::Shutdown { .. })
    ));
    assert_eq!(state.phase(), SymbolServerPhase::Closed);
}

#[test]
fn eof_cancels_without_writing_and_closes_after_engine_drains() {
    let mut state = state(2);
    handshake(&mut state, 7);
    let request = request(1, 1, 7);
    let key = SymbolServerRequestKey::from(&request);
    let (_, token) =
        started(&state.handle_frame(SymbolServerClientFrame::definition(request.clone())))
            .expect("start");

    assert!(state.handle_eof().is_empty());
    assert!(token.is_cancelled());
    assert_eq!(state.phase(), SymbolServerPhase::Draining);

    assert!(
        state
            .finish_definition(key, Ok(result(&request)))
            .is_empty()
    );
    assert_eq!(state.phase(), SymbolServerPhase::Closed);
}

#[test]
fn eof_waits_for_mixed_engine_cleanup_without_writing_terminals() {
    let mut state = state(2);
    handshake(&mut state, 7);
    let definition = request(1, 1, 7);
    let usage = usage_request(2, 1, 7);
    let definition_key = SymbolServerRequestKey::from(&definition);
    let usage_key = SymbolServerRequestKey::from(&usage);
    let (_, definition_token) =
        started(&state.handle_frame(SymbolServerClientFrame::definition(definition.clone())))
            .expect("definition start");
    let (_, usage_token) = started_usage_at_position(
        &state.handle_frame(SymbolServerClientFrame::usage_at_position(usage.clone())),
    )
    .expect("usage start");

    assert!(state.handle_eof().is_empty());
    assert!(definition_token.is_cancelled());
    assert!(usage_token.is_cancelled());
    assert_eq!(state.phase(), SymbolServerPhase::Draining);
    assert!(
        state
            .finish_usage_at_position(usage_key, Ok(usage_result(&usage)))
            .is_empty()
    );
    assert_eq!(state.phase(), SymbolServerPhase::Draining);
    assert!(
        state
            .finish_definition(definition_key, Ok(result(&definition)))
            .is_empty()
    );
    assert_eq!(state.phase(), SymbolServerPhase::Closed);
}
