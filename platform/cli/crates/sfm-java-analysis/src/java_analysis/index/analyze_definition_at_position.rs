use super::JavaSymbolIndex;
use super::normalize_definition_at_position_context;
use super::validate_definition_request_workspace;
use crate::java_analysis::DefinitionAtPositionRequest;
use crate::java_analysis::DefinitionAtPositionResult;
use crate::java_analysis::DependencyJavaSymbolIndexBody;
use crate::java_analysis::JavaSourceWorkspace;
use eyre::Result;

/// Analyze the exact immutable editor snapshot in `request` against the
/// selected workspace and optional dependency index.
///
/// This is the shared direct-analysis entry point for the CLI and a future
/// long-lived provider. It validates the request's root identity, replaces
/// only the addressed document while parsing, and delegates symbol discovery
/// to the same `UsageCollector` used by ordinary usage queries.
///
/// # Errors
///
/// Returns an error when a workspace source cannot be read or parsed. Invalid
/// request/workspace combinations are represented as typed
/// [`DefinitionAtPositionResult`] values.
pub fn analyze_definition_at_position(
    workspace: &JavaSourceWorkspace,
    request: &DefinitionAtPositionRequest,
    dependencies: Option<&DependencyJavaSymbolIndexBody>,
) -> Result<DefinitionAtPositionResult> {
    if let Err(error) = validate_definition_request_workspace(workspace, request) {
        return Ok(DefinitionAtPositionResult::invalid_request(
            request,
            workspace.context.clone(),
            format!("{error:#}"),
        ));
    }
    let workspace = workspace.clone().with_source_overlay(
        &request.document.root_id,
        &request.document.root_relative_path,
        request.document.text.clone(),
    )?;
    let index = JavaSymbolIndex::build_workspace(&workspace, true, dependencies, None, None, None)?;
    let mut result = index.definition_at_position(request, &workspace);
    normalize_definition_at_position_context(workspace.context.clone(), dependencies, &mut result);
    for definition in &mut result.definitions {
        workspace
            .jdk_sources
            .enrich_span(&mut definition.identifier_span);
        workspace
            .jdk_sources
            .enrich_span(&mut definition.declaration_span);
    }
    Ok(result)
}
