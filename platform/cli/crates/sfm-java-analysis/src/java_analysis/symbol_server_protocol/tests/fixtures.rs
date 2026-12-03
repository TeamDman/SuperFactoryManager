use super::super::super::DefinitionAtPositionRequest;
use super::super::super::DefinitionAtPositionResult;
use super::super::super::DefinitionWorkspaceIdentityInput;
use super::super::super::JavaInteractionMapRequest;
use super::super::super::JavaSourceRootKind;
use super::super::super::UsageAtPositionRequest;
use super::super::super::UsageAtPositionResult;
use super::super::schema::DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES;
use super::super::schema::SYMBOL_SERVER_PROTOCOL_SCHEMA;
use super::super::symbol_server_capability::SymbolServerCapability;
use super::super::symbol_server_client_frame::SymbolServerClientFrame;
use super::super::symbol_server_client_hello::SymbolServerClientHello;
use super::super::symbol_server_workspace_output::SymbolServerWorkspaceOutput;
use super::super::symbol_server_workspace_root_output::SymbolServerWorkspaceRootOutput;
use crate::java_analysis::DefinitionDocumentInput;
use crate::java_analysis::DefinitionTextPositionInput;
use crate::java_analysis::JavaAnalysisContextOutput;
use crate::java_analysis::JavaClasspathMode;
use crate::java_analysis::JavaSourceRootOutput;
use crate::java_analysis::blake3_content_hash;

pub(super) fn hello() -> SymbolServerClientFrame {
    SymbolServerClientFrame::hello(SymbolServerClientHello {
        protocol_schema: SYMBOL_SERVER_PROTOCOL_SCHEMA.to_owned(),
        client_name: "Minecraft\nclient\0🦀".to_owned(),
        client_version: "test".to_owned(),
        capabilities: SymbolServerCapability::all().to_vec(),
        max_frame_bytes: DEFAULT_SYMBOL_SERVER_MAX_FRAME_BYTES as u64,
    })
}

pub(super) fn definition_request() -> DefinitionAtPositionRequest {
    let text = "package example;\n// embedded NUL \0 and Unicode 🦀\nclass A {}\n";
    let root = JavaSourceRootOutput {
        id: "custom-0".to_owned(),
        source_set: "custom".to_owned(),
        path: "source".to_owned(),
        kind: JavaSourceRootKind::Custom,
        exists: true,
    };
    DefinitionAtPositionRequest::new(
        7,
        3,
        DefinitionWorkspaceIdentityInput {
            branch: "1.19.2".to_owned(),
            classpath_mode: JavaClasspathMode::Isolated,
            source_roots: vec![root],
            classpath_fingerprint: "blake3:workspace".to_owned(),
            dependency_index_identity: None,
            workspace_fingerprint: concat!(
                "blake3:",
                "0000000000000000000000000000000000000000000000000000000000000000"
            )
            .to_owned(),
            workspace_generation: 11,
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
        DefinitionTextPositionInput::from_line_column(text, 3, 7).expect("fixture position"),
    )
}

pub(super) fn definition_result(
    request: &DefinitionAtPositionRequest,
) -> DefinitionAtPositionResult {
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
        "fixture terminal result",
    )
}

pub(super) fn usage_request() -> UsageAtPositionRequest {
    let request = definition_request();
    UsageAtPositionRequest::new(
        request.request_id,
        request.request_generation,
        request.workspace,
        request.document,
        request.position,
    )
}

pub(super) fn usage_result(request: &UsageAtPositionRequest) -> UsageAtPositionResult {
    UsageAtPositionResult::from_definition(definition_result(&request.as_definition_request()))
}

pub(super) fn interaction_map_request() -> JavaInteractionMapRequest {
    let request = definition_request();
    JavaInteractionMapRequest::new(
        request.request_id,
        request.request_generation,
        request.workspace,
        request.document,
    )
}

pub(super) fn served_workspace(workspace_generation: u64) -> SymbolServerWorkspaceOutput {
    let mut request_workspace = definition_request().workspace;
    request_workspace.workspace_generation = workspace_generation;
    SymbolServerWorkspaceOutput {
        request_workspace,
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
