use super::JavaDependencyResolutionDefinition;
use super::collect_type_declarations::is_type_kind;
use super::decode_method_descriptor::decode_method_descriptor;
use super::field_declaration::FieldDeclaration;
use super::indexed_declaration::IndexedDeclaration;
use super::method_declaration::MethodDeclaration;
use super::type_declaration::TypeDeclaration;
use crate::java_analysis::JavaSymbolKind;
use std::collections::BTreeSet;

pub(super) fn append_resolution_types(
    dependencies: &[JavaDependencyResolutionDefinition],
    types: &mut Vec<TypeDeclaration>,
) {
    let local_symbols = types
        .iter()
        .map(TypeDeclaration::symbol)
        .cloned()
        .collect::<BTreeSet<_>>();
    types.extend(
        dependencies
            .iter()
            .filter(|definition| {
                is_type_kind(definition.symbol.kind) && !local_symbols.contains(&definition.symbol)
            })
            .cloned()
            .map(|definition| TypeDeclaration {
                declaration: IndexedDeclaration::Resolution(definition),
            }),
    );
    types.sort();
    types.dedup();
}

pub(super) fn append_resolution_members(
    dependencies: &[JavaDependencyResolutionDefinition],
    fields: &mut Vec<FieldDeclaration>,
    methods: &mut Vec<MethodDeclaration>,
) {
    let local_fields = fields
        .iter()
        .map(FieldDeclaration::symbol)
        .cloned()
        .collect::<BTreeSet<_>>();
    let local_methods = methods
        .iter()
        .map(MethodDeclaration::symbol)
        .cloned()
        .collect::<BTreeSet<_>>();
    for definition in dependencies {
        match definition.symbol.kind {
            JavaSymbolKind::Field if !local_fields.contains(&definition.symbol) => {
                fields.push(FieldDeclaration {
                    declaration: IndexedDeclaration::Resolution(definition.clone()),
                    value_type: None,
                });
            }
            JavaSymbolKind::Method | JavaSymbolKind::Constructor
                if !local_methods.contains(&definition.symbol) =>
            {
                let (parameter_types, return_type) = definition
                    .symbol
                    .descriptor
                    .as_deref()
                    .and_then(decode_method_descriptor)
                    .unwrap_or_default();
                methods.push(MethodDeclaration {
                    declaration: IndexedDeclaration::Resolution(definition.clone()),
                    parameter_types,
                    return_type,
                });
            }
            _ => {}
        }
    }
    fields.sort();
    fields.dedup();
    methods.sort();
    methods.dedup();
}
