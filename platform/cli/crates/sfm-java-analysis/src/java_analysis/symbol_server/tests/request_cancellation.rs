use super::super::super::SymbolServerCancellationOutput;
use super::super::super::SymbolServerCancellationStatus;
use super::super::super::SymbolServerClientFrame;
use super::super::super::SymbolServerFrame;
use super::super::symbol_server_request_key::SymbolServerRequestKey;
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
fn java_interaction_map_cancellation_is_terminal_and_suppresses_late_generation() {
    let mut state = state(1);
    handshake(&mut state, 7);
    let request = interaction_map_request(1, 3, 7);
    let key = SymbolServerRequestKey::from(&request);
    let (_, token) = started_interaction_map(&state.handle_frame(
        SymbolServerClientFrame::java_interaction_map(request.clone()),
    ))
    .expect("map start effect");

    let cancelled =
        state.handle_frame(SymbolServerClientFrame::cancel(1, 3, 7, "document changed"));
    let late = state.finish_java_interaction_map(key, Ok(interaction_map_result(&request)));

    assert!(token.is_cancelled());
    assert!(cancelled.iter().any(|effect| matches!(
        sent_frame(effect),
        Some(SymbolServerFrame::JavaInteractionMapCancelled { cancellation, .. })
            if cancellation.request_id == 1
                && cancellation.request_generation == 3
                && cancellation.workspace_generation == 7
    )));
    assert_eq!(terminal_count(&cancelled, 1), 1);
    assert_eq!(terminal_count(&late, 1), 0);
}

#[test]
fn cancellation_before_request_prevents_engine_start() {
    let mut state = state(2);
    handshake(&mut state, 7);
    let cancel = state.handle_frame(SymbolServerClientFrame::cancel(1, 3, 7, "no longer needed"));
    assert_eq!(cancel.len(), 1);
    assert!(matches!(
        sent_frame(&cancel[0]),
        Some(SymbolServerFrame::Cancelled {
            cancellation: SymbolServerCancellationOutput {
                status: SymbolServerCancellationStatus::RecordedBeforeRequest,
                ..
            },
            ..
        })
    ));

    let effects = state.handle_frame(SymbolServerClientFrame::definition(request(1, 3, 7)));

    assert!(started(&effects).is_none());
    assert_eq!(terminal_count(&effects, 1), 1);
}

#[test]
fn cancellation_before_usage_request_prevents_engine_start() {
    let mut state = state(2);
    handshake(&mut state, 7);
    let cancel = state.handle_frame(SymbolServerClientFrame::cancel(
        1,
        3,
        7,
        "selection changed",
    ));
    assert!(matches!(
        cancel.first().and_then(sent_frame),
        Some(SymbolServerFrame::Cancelled {
            cancellation: SymbolServerCancellationOutput {
                status: SymbolServerCancellationStatus::RecordedBeforeRequest,
                ..
            },
            ..
        })
    ));

    let effects = state.handle_frame(SymbolServerClientFrame::usage_at_position(usage_request(
        1, 3, 7,
    )));

    assert!(started_usage_at_position(&effects).is_none());
    assert!(matches!(
        effects.first().and_then(sent_frame),
        Some(SymbolServerFrame::UsageAtPositionCancelled { cancellation, .. })
            if cancellation.request_id == 1
    ));
    assert_eq!(terminal_count(&effects, 1), 1);
}

#[test]
fn cancellation_during_request_emits_one_terminal_and_suppresses_completion() {
    let mut state = state(2);
    handshake(&mut state, 7);
    let request = request(1, 3, 7);
    let key = SymbolServerRequestKey::from(&request);
    let (_, token) =
        started(&state.handle_frame(SymbolServerClientFrame::definition(request.clone())))
            .expect("start effect");

    let cancelled = state.handle_frame(SymbolServerClientFrame::cancel(1, 3, 7, "cursor moved"));
    let completion = state.finish_definition(key, Ok(result(&request)));

    assert!(token.is_cancelled());
    assert_eq!(terminal_count(&cancelled, 1), 1);
    assert_eq!(terminal_count(&completion, 1), 0);
}

#[test]
fn cancelling_usage_does_not_cancel_a_mixed_definition_request() {
    let mut state = state(2);
    handshake(&mut state, 7);
    let definition = request(1, 3, 7);
    let usage = usage_request(2, 3, 7);
    let definition_key = SymbolServerRequestKey::from(&definition);
    let usage_key = SymbolServerRequestKey::from(&usage);
    let (_, definition_token) =
        started(&state.handle_frame(SymbolServerClientFrame::definition(definition.clone())))
            .expect("definition start");
    let (_, usage_token) = started_usage_at_position(
        &state.handle_frame(SymbolServerClientFrame::usage_at_position(usage.clone())),
    )
    .expect("usage start");

    let cancelled = state.handle_frame(SymbolServerClientFrame::cancel(
        2,
        3,
        7,
        "selection changed",
    ));

    assert!(!definition_token.is_cancelled());
    assert!(usage_token.is_cancelled());
    assert!(cancelled.iter().any(|effect| matches!(
        sent_frame(effect),
        Some(SymbolServerFrame::UsageAtPositionCancelled { cancellation, .. })
            if cancellation.request_id == 2
    )));
    assert!(
        state
            .finish_usage_at_position(usage_key, Ok(usage_result(&usage)))
            .is_empty()
    );
    assert_eq!(
        terminal_count(
            &state.finish_definition(definition_key, Ok(result(&definition))),
            1
        ),
        1
    );
}

#[test]
fn cancellation_after_completion_only_acknowledges_terminal_state() {
    let mut state = state(2);
    handshake(&mut state, 7);
    let request = request(1, 3, 7);
    let key = SymbolServerRequestKey::from(&request);
    assert!(
        started(&state.handle_frame(SymbolServerClientFrame::definition(request.clone())))
            .is_some()
    );
    let completed = state.finish_definition(key, Ok(result(&request)));
    assert_eq!(terminal_count(&completed, 1), 1);

    let cancelled = state.handle_frame(SymbolServerClientFrame::cancel(1, 3, 7, "late"));

    assert_eq!(terminal_count(&cancelled, 1), 0);
    assert_eq!(cancelled.len(), 1);
    assert!(matches!(
        sent_frame(&cancelled[0]),
        Some(SymbolServerFrame::Cancelled {
            cancellation: SymbolServerCancellationOutput {
                status: SymbolServerCancellationStatus::AlreadyTerminal,
                ..
            },
            ..
        })
    ));
}

#[test]
fn independent_request_generations_do_not_cancel_each_other() {
    let mut state = state(3);
    handshake(&mut state, 7);
    let first = request(1, 9, 7);
    let second = request(2, 1, 7);
    let first_key = SymbolServerRequestKey::from(&first);
    let second_key = SymbolServerRequestKey::from(&second);
    let (_, first_token) =
        started(&state.handle_frame(SymbolServerClientFrame::definition(first.clone())))
            .expect("first origin start");
    let (_, second_token) =
        started(&state.handle_frame(SymbolServerClientFrame::definition(second.clone())))
            .expect("second origin start");

    assert!(!first_token.is_cancelled());
    assert!(!second_token.is_cancelled());
    assert_eq!(
        terminal_count(&state.finish_definition(second_key, Ok(result(&second))), 2),
        1
    );
    assert_eq!(
        terminal_count(&state.finish_definition(first_key, Ok(result(&first))), 1),
        1
    );
}
