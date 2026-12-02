use super::JavaLiveDefinitionSurface;
use super::field_declaration::FieldDeclaration;
use super::indexed_declaration::IndexedDeclaration;
use super::method_declaration::MethodDeclaration;
use super::type_declaration::TypeDeclaration;
use std::collections::BTreeSet;

pub(super) fn append_live_types(
    live: &JavaLiveDefinitionSurface,
    types: &mut Vec<TypeDeclaration>,
) {
    let local_symbols = types
        .iter()
        .map(TypeDeclaration::symbol)
        .cloned()
        .collect::<BTreeSet<_>>();
    types.extend(
        live.types
            .iter()
            .filter(|definition| !local_symbols.contains(&definition.symbol))
            .cloned()
            .map(|definition| TypeDeclaration {
                declaration: IndexedDeclaration::Report(Box::new(definition)),
            }),
    );
    types.sort();
    types.dedup();
}

pub(super) fn append_live_members(
    live: &JavaLiveDefinitionSurface,
    fields: &mut Vec<FieldDeclaration>,
    methods: &mut Vec<MethodDeclaration>,
) {
    let local_fields = fields
        .iter()
        .map(FieldDeclaration::symbol)
        .cloned()
        .collect::<BTreeSet<_>>();
    fields.extend(
        live.fields
            .iter()
            .filter(|field| !local_fields.contains(&field.definition.symbol))
            .cloned()
            .map(|field| FieldDeclaration {
                declaration: IndexedDeclaration::Report(Box::new(field.definition)),
                value_type: field.value_type,
            }),
    );
    let local_methods = methods
        .iter()
        .map(MethodDeclaration::symbol)
        .cloned()
        .collect::<BTreeSet<_>>();
    methods.extend(
        live.methods
            .iter()
            .filter(|method| !local_methods.contains(&method.definition.symbol))
            .cloned()
            .map(|method| MethodDeclaration {
                declaration: IndexedDeclaration::Report(Box::new(method.definition)),
                parameter_types: method.parameter_types,
                return_type: method.return_type,
            }),
    );
    fields.sort();
    fields.dedup();
    methods.sort();
    methods.dedup();
}
