use super::super::super::SymbolServerClientFrame;
use super::super::super::SymbolServerDefinitionErrorOutput;
use super::super::super::SymbolServerFrame;
use super::super::symbol_server_request_key::SymbolServerRequestKey;
use super::super::symbol_server_state::JAVA_INTERACTION_MAP_FRAME_ENVELOPE_RESERVE_BYTES;
use super::fixtures::handshake;
use super::fixtures::interaction_map_request;
use super::fixtures::interaction_map_result;
use super::fixtures::request;
use super::fixtures::result;
use super::fixtures::sent_frame;
use super::fixtures::started;
use super::fixtures::started_interaction_map;
use super::fixtures::started_usage_at_position;
use super::fixtures::state;
use super::fixtures::terminal_count;
use super::fixtures::usage_request;
use super::fixtures::usage_result;

#[test]
fn pending_limit_is_bounded_and_rejection_is_terminal() {
    let mut state = state(1);
    handshake(&mut state, 7);
    assert!(
        started(&state.handle_frame(SymbolServerClientFrame::definition(request(1, 1, 7))))
            .is_some()
    );

    let effects = state.handle_frame(SymbolServerClientFrame::definition(request(2, 1, 7)));

    assert_eq!(terminal_count(&effects, 2), 1);
    assert_eq!(effects.len(), 1);
    assert!(matches!(
        sent_frame(&effects[0]),
        Some(SymbolServerFrame::DefinitionFailed {
            error: SymbolServerDefinitionErrorOutput { code, retryable: true, .. },
            ..
        }) if code == "server-busy"
    ));
    assert_eq!(state.pending_definition_count(), 1);
}

#[test]
fn pending_limit_is_shared_across_definition_and_usage_requests() {
    let mut state = state(1);
    handshake(&mut state, 7);
    assert!(
        started_usage_at_position(
            &state.handle_frame(SymbolServerClientFrame::usage_at_position(usage_request(
                1, 1, 7
            ),))
        )
        .is_some()
    );

    let effects = state.handle_frame(SymbolServerClientFrame::definition(request(2, 1, 7)));

    assert_eq!(terminal_count(&effects, 2), 1);
    assert!(matches!(
        sent_frame(&effects[0]),
        Some(SymbolServerFrame::DefinitionFailed {
            error: SymbolServerDefinitionErrorOutput {
                code,
                retryable: true,
                ..
            },
            ..
        }) if code == "server-busy"
    ));
    assert_eq!(state.pending_request_count(), 1);
    assert_eq!(state.pending_definition_count(), 0);
}

#[test]
fn definition_request_must_copy_the_exact_served_workspace_identity() {
    let mut state = state(2);
    handshake(&mut state, 7);
    let mut mismatched = request(1, 1, 7);
    mismatched.workspace.classpath_fingerprint = "blake3:guessed".to_owned();

    let effects = state.handle_frame(SymbolServerClientFrame::definition(mismatched));

    assert!(started(&effects).is_none());
    assert_eq!(effects.len(), 1);
    assert!(matches!(
        sent_frame(&effects[0]),
        Some(SymbolServerFrame::DefinitionFailed {
            error: SymbolServerDefinitionErrorOutput { code, .. },
            ..
        }) if code == "workspace-identity-mismatch"
    ));
}

#[test]
fn equal_generation_requests_can_complete_out_of_order() {
    let mut state = state(2);
    handshake(&mut state, 7);
    let first = request(1, 4, 7);
    let second = request(2, 4, 7);
    let first_key = SymbolServerRequestKey::from(&first);
    let second_key = SymbolServerRequestKey::from(&second);
    assert!(
        started(&state.handle_frame(SymbolServerClientFrame::definition(first.clone()))).is_some()
    );
    assert!(
        started(&state.handle_frame(SymbolServerClientFrame::definition(second.clone()))).is_some()
    );

    let second_effects = state.finish_definition(second_key, Ok(result(&second)));
    let first_effects = state.finish_definition(first_key, Ok(result(&first)));

    assert_eq!(terminal_count(&second_effects, 2), 1);
    assert_eq!(terminal_count(&first_effects, 1), 1);
    assert_eq!(state.pending_definition_count(), 0);
}

#[test]
fn definition_and_usage_requests_share_bounds_and_complete_out_of_order() {
    let mut state = state(2);
    handshake(&mut state, 7);
    let definition = request(1, 4, 7);
    let usage = usage_request(2, 4, 7);
    let definition_key = SymbolServerRequestKey::from(&definition);
    let usage_key = SymbolServerRequestKey::from(&usage);

    assert!(
        started(&state.handle_frame(SymbolServerClientFrame::definition(definition.clone())))
            .is_some()
    );
    assert!(
        started_usage_at_position(
            &state.handle_frame(SymbolServerClientFrame::usage_at_position(usage.clone()))
        )
        .is_some()
    );
    assert_eq!(state.pending_request_count(), 2);
    assert_eq!(state.pending_definition_count(), 1);

    let usage_effects = state.finish_usage_at_position(usage_key, Ok(usage_result(&usage)));
    let definition_effects = state.finish_definition(definition_key, Ok(result(&definition)));

    assert!(matches!(
        usage_effects.first().and_then(sent_frame),
        Some(SymbolServerFrame::UsageAtPositionResult { result, .. })
            if result.request_id == 2
    ));
    assert!(matches!(
        definition_effects.first().and_then(sent_frame),
        Some(SymbolServerFrame::DefinitionResult { result, .. })
            if result.request_id == 1
    ));
    assert_eq!(state.pending_request_count(), 0);
}

#[test]
fn java_interaction_map_uses_shared_bounds_and_generation_tagged_terminal() {
    let mut state = state(1);
    handshake(&mut state, 7);
    let map_request = interaction_map_request(1, 4, 7);
    let key = SymbolServerRequestKey::from(&map_request);

    let effects = state.handle_frame(SymbolServerClientFrame::java_interaction_map(
        map_request.clone(),
    ));
    let (started_request, _) = started_interaction_map(&effects).expect("map start effect");
    assert_eq!(started_request.request_id, map_request.request_id);
    assert_eq!(
        started_request.request_generation,
        map_request.request_generation
    );
    assert_eq!(started_request.workspace, map_request.workspace);
    assert_eq!(started_request.document, map_request.document);
    assert_eq!(
        started_request.window.max_encoded_bytes,
        4096 - JAVA_INTERACTION_MAP_FRAME_ENVELOPE_RESERVE_BYTES as u64
    );
    assert_eq!(state.pending_request_count(), 1);

    let busy = state.handle_frame(SymbolServerClientFrame::definition(request(2, 4, 7)));
    assert!(matches!(
        busy.first().and_then(sent_frame),
        Some(SymbolServerFrame::DefinitionFailed {
            error: SymbolServerDefinitionErrorOutput { code, .. },
            ..
        }) if code == "server-busy"
    ));

    let completed =
        state.finish_java_interaction_map(key, Ok(interaction_map_result(&map_request)));
    assert!(matches!(
        completed.first().and_then(sent_frame),
        Some(SymbolServerFrame::JavaInteractionMapResult { result, .. })
            if result.request_id == 1
                && result.request_generation == 4
                && result.workspace_generation == 7
    ));
    assert_eq!(terminal_count(&completed, 1), 1);
    assert_eq!(state.pending_request_count(), 0);
}
