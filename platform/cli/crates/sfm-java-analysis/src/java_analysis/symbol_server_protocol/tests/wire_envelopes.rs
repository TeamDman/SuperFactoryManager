use super::super::schema::SYMBOL_SERVER_CANCEL_SCHEMA;
use super::super::schema::SYMBOL_SERVER_DEFINITION_SCHEMA;
use super::super::schema::SYMBOL_SERVER_ERROR_SCHEMA;
use super::super::schema::SYMBOL_SERVER_HELLO_SCHEMA;
use super::super::schema::SYMBOL_SERVER_PING_SCHEMA;
use super::super::schema::SYMBOL_SERVER_PROTOCOL_SCHEMA;
use super::super::schema::SYMBOL_SERVER_SHUTDOWN_SCHEMA;
use super::super::schema::SYMBOL_SERVER_USAGE_AT_POSITION_SCHEMA;
use super::super::schema::SYMBOL_SERVER_WORKSPACE_GENERATION_SCHEMA;
use super::super::symbol_server_cancellation_output::SymbolServerCancellationOutput;
use super::super::symbol_server_cancellation_status::SymbolServerCancellationStatus;
use super::super::symbol_server_capability::SymbolServerCapability;
use super::super::symbol_server_client_frame::SymbolServerClientFrame;
use super::super::symbol_server_client_hello::SymbolServerClientHello;
use super::super::symbol_server_definition_cancelled_output::SymbolServerDefinitionCancelledOutput;
use super::super::symbol_server_definition_error_output::SymbolServerDefinitionErrorOutput;
use super::super::symbol_server_dependency_source_root_output::SymbolServerDependencySourceRootOutput;
use super::super::symbol_server_error_disposition::SymbolServerErrorDisposition;
use super::super::symbol_server_error_output::SymbolServerErrorOutput;
use super::super::symbol_server_frame::SymbolServerFrame;
use super::super::symbol_server_hello_output::SymbolServerHelloOutput;
use super::super::symbol_server_usage_at_position_cancelled_output::SymbolServerUsageAtPositionCancelledOutput;
use super::super::symbol_server_usage_at_position_error_output::SymbolServerUsageAtPositionErrorOutput;
use super::super::symbol_server_workspace_generation_output::SymbolServerWorkspaceGenerationOutput;
use super::fixtures::served_workspace;

#[test]
fn simple_client_json_envelopes_are_stable_for_java_interop() {
    assert_eq!(
        facet_json::to_string(&SymbolServerClientFrame::ping(42)).expect("ping JSON"),
        r#"{"kind":"ping","schema":"sfm.symbol-server.ping/1","nonce":42}"#
    );
    assert_eq!(
        facet_json::to_string(&SymbolServerClientFrame::cancel(
            7,
            3,
            11,
            "cursor\nchanged"
        ))
        .expect("cancel JSON"),
        r#"{"kind":"cancel","schema":"sfm.symbol-server.cancel/1","request_id":7,"request_generation":3,"workspace_generation":11,"reason":"cursor\nchanged"}"#
    );
    assert_eq!(
        facet_json::to_string(&SymbolServerClientFrame::workspace_generation(12))
            .expect("workspace JSON"),
        r#"{"kind":"workspace-generation","schema":"sfm.symbol-server.workspace-generation/1","workspace_generation":12}"#
    );
    assert_eq!(
        facet_json::to_string(&SymbolServerClientFrame::shutdown("done")).expect("shutdown JSON"),
        r#"{"kind":"shutdown","schema":"sfm.symbol-server.shutdown/1","reason":"done"}"#
    );
}

#[test]
fn hello_json_envelopes_are_stable_for_java_interop() {
    assert_eq!(
        facet_json::to_string(&SymbolServerClientFrame::hello(SymbolServerClientHello {
            protocol_schema: SYMBOL_SERVER_PROTOCOL_SCHEMA.to_owned(),
            client_name: "minecraft".to_owned(),
            client_version: "1".to_owned(),
            capabilities: SymbolServerCapability::all().to_vec(),
            max_frame_bytes: 16_777_216,
        }))
        .expect("client hello JSON"),
        r#"{"kind":"hello","schema":"sfm.symbol-server.hello/1","hello":{"protocol_schema":"sfm.symbol-server/1","client_name":"minecraft","client_version":"1","capabilities":["definition-at-position","cancellation","workspace-generation","ping","shutdown","usage-at-position","java-interaction-map"],"max_frame_bytes":16777216}}"#
    );
    assert_eq!(
        facet_json::to_string(&SymbolServerFrame::Hello {
            schema: SYMBOL_SERVER_HELLO_SCHEMA.to_owned(),
            hello: SymbolServerHelloOutput {
                protocol_schema: SYMBOL_SERVER_PROTOCOL_SCHEMA.to_owned(),
                server_name: "sfm-propagate-changes".to_owned(),
                server_version: "1".to_owned(),
                capabilities: SymbolServerCapability::all().to_vec(),
                max_frame_bytes: 16_777_216,
                max_pending_definitions: 8,
                workspace: served_workspace(7),
            },
        })
        .expect("server hello JSON"),
        r#"{"kind":"hello","schema":"sfm.symbol-server.hello/1","hello":{"protocol_schema":"sfm.symbol-server/1","server_name":"sfm-propagate-changes","server_version":"1","capabilities":["definition-at-position","cancellation","workspace-generation","ping","shutdown","usage-at-position","java-interaction-map"],"max_frame_bytes":16777216,"max_pending_definitions":8,"workspace":{"request_workspace":{"branch":"1.19.2","classpath_mode":"isolated","source_roots":[{"id":"custom-0","source_set":"custom","path":"source","kind":"custom","exists":true}],"classpath_fingerprint":"blake3:workspace","workspace_fingerprint":"blake3:0000000000000000000000000000000000000000000000000000000000000000","workspace_generation":7},"roots":[{"canonical_absolute_path":"C:/workspace/source","root_id":"custom-0","source_set":"custom","report_root_path":"source"}],"dependency_source_roots":[],"managed_source_roots":[]}}}"#
    );
}

#[test]
fn dependency_source_root_json_is_stable_for_java_interop() {
    let mut workspace = served_workspace(7);
    workspace
        .dependency_source_roots
        .push(SymbolServerDependencySourceRootOutput {
            canonical_absolute_path: "C:/workspace/dependencies/forge".to_owned(),
            root_id: "dependency-source-0".to_owned(),
            source_set: "dependency:forge".to_owned(),
            report_prefix: "dependency/forge/userdev/loader-pipeline".to_owned(),
        });
    workspace.validate().expect("dependency workspace");

    assert_eq!(
        facet_json::to_string(&workspace).expect("dependency workspace JSON"),
        r#"{"request_workspace":{"branch":"1.19.2","classpath_mode":"isolated","source_roots":[{"id":"custom-0","source_set":"custom","path":"source","kind":"custom","exists":true}],"classpath_fingerprint":"blake3:workspace","workspace_fingerprint":"blake3:0000000000000000000000000000000000000000000000000000000000000000","workspace_generation":7},"roots":[{"canonical_absolute_path":"C:/workspace/source","root_id":"custom-0","source_set":"custom","report_root_path":"source"}],"dependency_source_roots":[{"canonical_absolute_path":"C:/workspace/dependencies/forge","root_id":"dependency-source-0","source_set":"dependency:forge","report_prefix":"dependency/forge/userdev/loader-pipeline"}],"managed_source_roots":[]}"#
    );
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the fixture intentionally spells out every stable wire envelope"
)]
fn simple_server_json_envelopes_are_stable_for_java_interop() {
    let cases = [
        (
            SymbolServerFrame::DefinitionCancelled {
                schema: SYMBOL_SERVER_DEFINITION_SCHEMA.to_owned(),
                cancellation: SymbolServerDefinitionCancelledOutput {
                    request_id: 7,
                    request_generation: 3,
                    workspace_generation: 11,
                    reason: "cursor moved".to_owned(),
                },
            },
            r#"{"kind":"definition-cancelled","schema":"sfm.symbol-server.definition/1","cancellation":{"request_id":7,"request_generation":3,"workspace_generation":11,"reason":"cursor moved"}}"#,
        ),
        (
            SymbolServerFrame::DefinitionFailed {
                schema: SYMBOL_SERVER_DEFINITION_SCHEMA.to_owned(),
                error: SymbolServerDefinitionErrorOutput {
                    request_id: 7,
                    request_generation: 3,
                    workspace_generation: 11,
                    code: "server-busy".to_owned(),
                    message: "pending limit reached".to_owned(),
                    retryable: true,
                },
            },
            r#"{"kind":"definition-failed","schema":"sfm.symbol-server.definition/1","error":{"request_id":7,"request_generation":3,"workspace_generation":11,"code":"server-busy","message":"pending limit reached","retryable":true}}"#,
        ),
        (
            SymbolServerFrame::UsageAtPositionCancelled {
                schema: SYMBOL_SERVER_USAGE_AT_POSITION_SCHEMA.to_owned(),
                cancellation: SymbolServerUsageAtPositionCancelledOutput {
                    request_id: 8,
                    request_generation: 4,
                    workspace_generation: 11,
                    reason: "selection changed".to_owned(),
                },
            },
            r#"{"kind":"usage-at-position-cancelled","schema":"sfm.symbol-server.usage-at-position/1","cancellation":{"request_id":8,"request_generation":4,"workspace_generation":11,"reason":"selection changed"}}"#,
        ),
        (
            SymbolServerFrame::UsageAtPositionFailed {
                schema: SYMBOL_SERVER_USAGE_AT_POSITION_SCHEMA.to_owned(),
                error: SymbolServerUsageAtPositionErrorOutput {
                    request_id: 8,
                    request_generation: 4,
                    workspace_generation: 11,
                    code: "server-busy".to_owned(),
                    message: "pending limit reached".to_owned(),
                    retryable: true,
                },
            },
            r#"{"kind":"usage-at-position-failed","schema":"sfm.symbol-server.usage-at-position/1","error":{"request_id":8,"request_generation":4,"workspace_generation":11,"code":"server-busy","message":"pending limit reached","retryable":true}}"#,
        ),
        (
            SymbolServerFrame::Cancelled {
                schema: SYMBOL_SERVER_CANCEL_SCHEMA.to_owned(),
                cancellation: SymbolServerCancellationOutput {
                    request_id: 7,
                    request_generation: 3,
                    workspace_generation: 11,
                    status: SymbolServerCancellationStatus::CancellationRequested,
                },
            },
            r#"{"kind":"cancelled","schema":"sfm.symbol-server.cancel/1","cancellation":{"request_id":7,"request_generation":3,"workspace_generation":11,"status":"cancellation-requested"}}"#,
        ),
        (
            SymbolServerFrame::WorkspaceGeneration {
                schema: SYMBOL_SERVER_WORKSPACE_GENERATION_SCHEMA.to_owned(),
                update: SymbolServerWorkspaceGenerationOutput {
                    workspace: served_workspace(12),
                    cancelled_requests: 2,
                },
            },
            r#"{"kind":"workspace-generation","schema":"sfm.symbol-server.workspace-generation/1","update":{"workspace":{"request_workspace":{"branch":"1.19.2","classpath_mode":"isolated","source_roots":[{"id":"custom-0","source_set":"custom","path":"source","kind":"custom","exists":true}],"classpath_fingerprint":"blake3:workspace","workspace_fingerprint":"blake3:0000000000000000000000000000000000000000000000000000000000000000","workspace_generation":12},"roots":[{"canonical_absolute_path":"C:/workspace/source","root_id":"custom-0","source_set":"custom","report_root_path":"source"}],"dependency_source_roots":[],"managed_source_roots":[]},"cancelled_requests":2}}"#,
        ),
        (
            SymbolServerFrame::Pong {
                schema: SYMBOL_SERVER_PING_SCHEMA.to_owned(),
                nonce: 42,
            },
            r#"{"kind":"pong","schema":"sfm.symbol-server.ping/1","nonce":42}"#,
        ),
        (
            SymbolServerFrame::Shutdown {
                schema: SYMBOL_SERVER_SHUTDOWN_SCHEMA.to_owned(),
            },
            r#"{"kind":"shutdown","schema":"sfm.symbol-server.shutdown/1"}"#,
        ),
        (
            SymbolServerFrame::Error {
                schema: SYMBOL_SERVER_ERROR_SCHEMA.to_owned(),
                error: SymbolServerErrorOutput {
                    code: "hello-required".to_owned(),
                    message: "hello must be first".to_owned(),
                    disposition: SymbolServerErrorDisposition::Fatal,
                    request_id: None,
                    request_generation: None,
                },
            },
            r#"{"kind":"error","schema":"sfm.symbol-server.error/1","error":{"code":"hello-required","message":"hello must be first","disposition":"fatal","request_id":null,"request_generation":null}}"#,
        ),
    ];

    for (frame, expected) in cases {
        assert_eq!(
            facet_json::to_string(&frame).expect("server JSON"),
            expected
        );
    }
}
