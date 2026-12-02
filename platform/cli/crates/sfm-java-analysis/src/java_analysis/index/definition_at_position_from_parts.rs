use super::definition_at_position_span;
use super::index_fingerprint::index_fingerprint;
use super::index_source_evidence::IndexSourceEvidence;
use crate::java_analysis::DEFINITION_AT_POSITION_RESULT_SCHEMA;
use crate::java_analysis::DefinitionAtPositionDefinitionOutput;
use crate::java_analysis::DefinitionAtPositionOutcome;
use crate::java_analysis::DefinitionAtPositionRequest;
use crate::java_analysis::DefinitionAtPositionResult;
use crate::java_analysis::DefinitionDocumentIdentityOutput;
use crate::java_analysis::JavaAnalysisContextOutput;
use crate::java_analysis::JavaAnalysisDiagnosticOutput;
use crate::java_analysis::JavaSourceWorkspace;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use crate::java_analysis::JavaSymbolIdentityOutput;
use crate::java_analysis::JavaSymbolUsageOutput;
use crate::java_analysis::SymbolQueryCompleteness;
use crate::java_analysis::blake3_content_hash;
use std::collections::BTreeSet;

pub(super) fn definition_at_position_from_parts<'diagnostic>(
    mut context: JavaAnalysisContextOutput,
    resolve_definitions: impl FnOnce(
        &BTreeSet<JavaSymbolIdentityOutput>,
    ) -> Vec<JavaSymbolDefinitionOutput>,
    usages: &[JavaSymbolUsageOutput],
    diagnostics: impl IntoIterator<Item = &'diagnostic JavaAnalysisDiagnosticOutput>,
    request: &DefinitionAtPositionRequest,
    workspace: &JavaSourceWorkspace,
) -> DefinitionAtPositionResult {
    let current_source_hash = blake3_content_hash(&request.document.text);
    let offset = request.position.byte_offset;
    let containing = usages
        .iter()
        .filter(|usage| {
            usage.span.path == request.document.report_path
                && usage.span.source_set == request.document.source_set
                && usage.span.source_hash == current_source_hash
                && usage.span.start_byte <= offset
                && offset < usage.span.end_byte
        })
        .collect::<Vec<_>>();
    let narrowest_width = containing
        .iter()
        .map(|usage| usage.span.end_byte.saturating_sub(usage.span.start_byte))
        .min();
    let mut symbols = containing
        .into_iter()
        .filter(|usage| {
            narrowest_width.is_some_and(|width| {
                usage.span.end_byte.saturating_sub(usage.span.start_byte) == width
            })
        })
        .map(|usage| usage.target.clone())
        .collect::<Vec<_>>();
    symbols.sort();
    symbols.dedup();

    let selected_symbols = symbols.iter().cloned().collect::<BTreeSet<_>>();
    let mut report_definitions = resolve_definitions(&selected_symbols);
    report_definitions.sort();
    report_definitions.dedup();
    let outcome = if symbols.is_empty() {
        DefinitionAtPositionOutcome::NoSymbol
    } else if symbols.len() > 1 || report_definitions.len() > 1 {
        DefinitionAtPositionOutcome::Ambiguous
    } else if report_definitions.is_empty() {
        DefinitionAtPositionOutcome::NoDefinition
    } else {
        DefinitionAtPositionOutcome::Success
    };
    let mut diagnostics = diagnostics
        .into_iter()
        .filter(|diagnostic| {
            diagnostic.span.as_ref().is_some_and(|span| {
                span.path == request.document.report_path
                    && span.source_set == request.document.source_set
                    && span.source_hash == current_source_hash
            })
        })
        .cloned()
        .collect::<Vec<_>>();
    diagnostics.sort();
    diagnostics.dedup();

    context.index_fingerprint = index_fingerprint(
        &[IndexSourceEvidence {
            report_path: request.document.report_path.clone(),
            source_set: request.document.source_set.clone(),
            source_hash: current_source_hash,
        }],
        &report_definitions,
        &[],
        &diagnostics,
    );
    let mut definitions = report_definitions
        .iter()
        .map(|definition| definition_at_position_definition(definition, workspace, request))
        .collect::<Vec<_>>();
    definitions.sort();
    definitions.dedup();

    DefinitionAtPositionResult {
        schema: DEFINITION_AT_POSITION_RESULT_SCHEMA.to_owned(),
        request_id: request.request_id,
        request_generation: request.request_generation,
        workspace_generation: request.workspace.workspace_generation,
        outcome,
        context,
        document: DefinitionDocumentIdentityOutput::from(&request.document),
        position: request.position,
        symbols,
        definitions,
        completeness: SymbolQueryCompleteness::Complete,
        diagnostics,
        recovery_actions: Vec::new(),
        dependency_index: None,
    }
}

pub(crate) fn definition_at_position_definition(
    definition: &JavaSymbolDefinitionOutput,
    workspace: &JavaSourceWorkspace,
    request: &DefinitionAtPositionRequest,
) -> DefinitionAtPositionDefinitionOutput {
    DefinitionAtPositionDefinitionOutput {
        symbol: definition.symbol.clone(),
        identifier_span: definition_at_position_span(
            &definition.identifier_span,
            workspace,
            request,
        ),
        declaration_span: definition_at_position_span(
            &definition.declaration_span,
            workspace,
            request,
        ),
        confidence: definition.confidence,
    }
}
