use super::decode_method_descriptor::decode_method_descriptor;
use super::field_declaration::FieldDeclaration;
use super::indexed_declaration::IndexedDeclaration;
use super::method_declaration::MethodDeclaration;
use super::type_declaration::TypeDeclaration;
use crate::java_analysis::DependencyJavaSymbolIndexBody;
use crate::java_analysis::JavaSymbolKind;
use std::collections::BTreeSet;

pub(super) fn append_dependency_types(
    dependencies: &DependencyJavaSymbolIndexBody,
    types: &mut Vec<TypeDeclaration>,
) {
    let local_symbols = types
        .iter()
        .map(TypeDeclaration::symbol)
        .cloned()
        .collect::<BTreeSet<_>>();
    for definition in &dependencies.definitions {
        match definition.symbol.kind {
            JavaSymbolKind::Class
            | JavaSymbolKind::Interface
            | JavaSymbolKind::Enum
            | JavaSymbolKind::Record
            | JavaSymbolKind::Annotation
                if !local_symbols.contains(&definition.symbol) =>
            {
                types.push(TypeDeclaration {
                    declaration: IndexedDeclaration::Report(Box::new(definition.clone())),
                });
            }
            _ => {}
        }
    }
    types.sort();
    types.dedup();
}

pub(super) fn append_dependency_members(
    dependencies: &DependencyJavaSymbolIndexBody,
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
    for definition in &dependencies.definitions {
        match definition.symbol.kind {
            JavaSymbolKind::Field if !local_fields.contains(&definition.symbol) => {
                fields.push(FieldDeclaration {
                    declaration: IndexedDeclaration::Report(Box::new(definition.clone())),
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
                    declaration: IndexedDeclaration::Report(Box::new(definition.clone())),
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
