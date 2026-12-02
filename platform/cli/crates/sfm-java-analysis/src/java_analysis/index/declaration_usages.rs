use super::field_declaration::FieldDeclaration;
use super::java_index_model::JavaIndexModel;
use super::method_declaration::MethodDeclaration;
use super::type_declaration::TypeDeclaration;
use crate::java_analysis::JavaSymbolUsageOutput;
use crate::java_analysis::JavaUsageKind;

pub(super) fn declaration_usages(model: &JavaIndexModel) -> Vec<JavaSymbolUsageOutput> {
    model
        .resolution
        .types
        .iter()
        .filter_map(TypeDeclaration::output)
        .chain(
            model
                .resolution
                .fields
                .iter()
                .filter_map(FieldDeclaration::output),
        )
        .chain(
            model
                .resolution
                .methods
                .iter()
                .filter_map(MethodDeclaration::output),
        )
        .map(|definition| JavaSymbolUsageOutput {
            target: definition.symbol.clone(),
            kind: JavaUsageKind::Declaration,
            span: definition.identifier_span.clone(),
            confidence: definition.confidence,
        })
        .collect()
}

pub(super) fn declaration_usages_for_files(model: &JavaIndexModel) -> Vec<JavaSymbolUsageOutput> {
    model
        .resolution
        .types
        .iter()
        .filter_map(TypeDeclaration::output)
        .chain(
            model
                .resolution
                .fields
                .iter()
                .filter_map(FieldDeclaration::output),
        )
        .chain(
            model
                .resolution
                .methods
                .iter()
                .filter_map(MethodDeclaration::output),
        )
        .filter(|definition| {
            model.files.iter().any(|file| {
                definition.identifier_span.path == file.report_path
                    && definition.identifier_span.source_set == file.source_set
                    && definition.identifier_span.source_hash == file.source_hash
            })
        })
        .map(|definition| JavaSymbolUsageOutput {
            target: definition.symbol.clone(),
            kind: JavaUsageKind::Declaration,
            span: definition.identifier_span.clone(),
            confidence: definition.confidence,
        })
        .collect()
}
