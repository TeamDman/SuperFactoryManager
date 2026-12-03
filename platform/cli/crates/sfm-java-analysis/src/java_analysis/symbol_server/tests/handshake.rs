use super::super::super::SYMBOL_SERVER_PROTOCOL_SCHEMA;
use super::super::super::SymbolServerCapability;
use super::super::super::SymbolServerClientFrame;
use super::super::super::SymbolServerClientHello;
use super::super::super::SymbolServerErrorDisposition;
use super::super::super::SymbolServerErrorOutput;
use super::super::super::SymbolServerFrame;
use super::super::super::SymbolServerHelloOutput;
use super::super::super::SymbolServerJavaInteractionMapErrorOutput;
use super::super::super::SymbolServerUsageAtPositionErrorOutput;
use super::super::symbol_server_phase::SymbolServerPhase;
use super::super::symbol_server_request_key::SymbolServerRequestKey;
use super::fixtures::interaction_map_request;
use super::fixtures::request;
use super::fixtures::result;
use super::fixtures::sent_frame;
use super::fixtures::started;
use super::fixtures::started_interaction_map;
use super::fixtures::state;
use super::fixtures::terminal_count;
use super::fixtures::usage_request;

#[test]
fn handshake_is_required_and_schema_failure_is_fatal() {
    let mut state = state(2);
    let effects = state.handle_frame(SymbolServerClientFrame::ping(1));
    assert!(matches!(
        effects.first().and_then(sent_frame),
        Some(SymbolServerFrame::Error {
            error: SymbolServerErrorOutput {
                disposition: SymbolServerErrorDisposition::Fatal,
                ..
            },
            ..
        })
    ));
    assert_eq!(state.phase(), SymbolServerPhase::Closed);
}

#[test]
fn java_interaction_map_requires_capability_negotiation() {
    let mut state = state(1);
    let effects = state.handle_frame(SymbolServerClientFrame::hello(SymbolServerClientHello {
        protocol_schema: SYMBOL_SERVER_PROTOCOL_SCHEMA.to_owned(),
        client_name: "pre-map-client".to_owned(),
        client_version: "1".to_owned(),
        capabilities: vec![
            SymbolServerCapability::DefinitionAtPosition,
            SymbolServerCapability::Cancellation,
            SymbolServerCapability::WorkspaceGeneration,
            SymbolServerCapability::Ping,
            SymbolServerCapability::Shutdown,
        ],
        max_frame_bytes: 4096,
    }));
    assert!(matches!(
        effects.first().and_then(sent_frame),
        Some(SymbolServerFrame::Hello {
            hello: SymbolServerHelloOutput { capabilities, .. },
            ..
        }) if !capabilities.contains(&SymbolServerCapability::JavaInteractionMap)
    ));

    let rejected = state.handle_frame(SymbolServerClientFrame::java_interaction_map(
        interaction_map_request(1, 1, 7),
    ));
    assert!(started_interaction_map(&rejected).is_none());
    assert!(matches!(
        rejected.first().and_then(sent_frame),
        Some(SymbolServerFrame::JavaInteractionMapFailed {
            error: SymbolServerJavaInteractionMapErrorOutput { code, .. },
            ..
        }) if code == "capability-not-negotiated"
    ));
}

#[test]
fn usage_capability_is_additive_for_definition_only_clients() {
    let mut state = state(2);
    let effects = state.handle_frame(SymbolServerClientFrame::hello(SymbolServerClientHello {
        protocol_schema: SYMBOL_SERVER_PROTOCOL_SCHEMA.to_owned(),
        client_name: "definition-only-client".to_owned(),
        client_version: "1".to_owned(),
        capabilities: vec![
            SymbolServerCapability::DefinitionAtPosition,
            SymbolServerCapability::Cancellation,
            SymbolServerCapability::WorkspaceGeneration,
            SymbolServerCapability::Ping,
            SymbolServerCapability::Shutdown,
        ],
        max_frame_bytes: 4096,
    }));
    assert!(matches!(
        effects.first().and_then(sent_frame),
        Some(SymbolServerFrame::Hello {
            hello: SymbolServerHelloOutput { capabilities, .. },
            ..
        }) if !capabilities.contains(&SymbolServerCapability::UsageAtPosition)
    ));

    let definition = request(1, 1, 7);
    let definition_key = SymbolServerRequestKey::from(&definition);
    assert!(
        started(&state.handle_frame(SymbolServerClientFrame::definition(definition.clone())))
            .is_some()
    );
    assert_eq!(
        terminal_count(
            &state.finish_definition(definition_key, Ok(result(&definition))),
            1
        ),
        1
    );

    let rejected = state.handle_frame(SymbolServerClientFrame::usage_at_position(usage_request(
        2, 1, 7,
    )));
    assert!(matches!(
        rejected.first().and_then(sent_frame),
        Some(SymbolServerFrame::UsageAtPositionFailed {
            error: SymbolServerUsageAtPositionErrorOutput { code, .. },
            ..
        }) if code == "capability-not-negotiated"
    ));
}
