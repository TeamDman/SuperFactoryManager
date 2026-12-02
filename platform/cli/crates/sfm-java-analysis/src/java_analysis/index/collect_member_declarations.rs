use super::MAX_AST_WALK_DEPTH;
use super::collect_type_declarations::qualify_name;
use super::field_declaration::FieldDeclaration;
use super::indexed_declaration::IndexedDeclaration;
use super::method_declaration::MethodDeclaration;
use super::raw_field_declaration::RawFieldDeclaration;
use super::raw_method_declaration::RawMethodDeclaration;
use super::resolve_java_type::resolve_java_type;
use super::resolve_java_type::resolve_java_type_with_descriptor;
use super::resolve_java_type::type_resolution_diagnostic;
use super::type_lookup::TypeLookup;
use crate::java_analysis::JavaAnalysisDiagnosticOutput;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use crate::java_analysis::JavaSymbolIdentityOutput;
use crate::java_analysis::JavaSymbolKind;
use crate::java_analysis::ResolutionConfidence;
use crate::java_analysis::java_file_facts::raw_parameter_type;
use crate::java_analysis::syntax::JavaSyntaxFile;
use crate::java_analysis::syntax::declaration_name_node;
use crate::java_analysis::syntax::is_nonsemantic_literal_or_comment;
use crate::java_analysis::syntax::is_type_declaration;
use crate::java_analysis::syntax::named_children;
use tree_sitter_patched_arborium::Node;

#[expect(
    clippy::too_many_lines,
    reason = "field and callable declarations share one ordered resolution pass"
)]
pub(super) fn collect_member_declarations(
    files: &[JavaSyntaxFile],
    type_lookup: &TypeLookup,
) -> (
    Vec<FieldDeclaration>,
    Vec<MethodDeclaration>,
    Vec<JavaAnalysisDiagnosticOutput>,
) {
    let mut raw_fields = Vec::new();
    let mut raw_methods = Vec::new();
    for (file_index, file) in files.iter().enumerate() {
        collect_raw_members(
            file,
            file_index,
            file.tree.root_node(),
            0,
            None,
            &mut raw_fields,
            &mut raw_methods,
        );
    }

    raw_fields.sort_by(|left, right| {
        (
            &left.owner,
            left.name_node_range.start,
            left.name_node_range.end,
            left.file_index,
        )
            .cmp(&(
                &right.owner,
                right.name_node_range.start,
                right.name_node_range.end,
                right.file_index,
            ))
    });
    raw_methods.sort_by(|left, right| {
        (
            &left.owner,
            &left.name,
            left.name_node_range.start,
            left.name_node_range.end,
            left.file_index,
        )
            .cmp(&(
                &right.owner,
                &right.name,
                right.name_node_range.start,
                right.name_node_range.end,
                right.file_index,
            ))
    });

    let mut diagnostics = Vec::new();
    let mut fields = Vec::new();
    for raw in raw_fields {
        let file = &files[raw.file_index];
        let value_type = match resolve_java_type(&raw.raw_type, file, &raw.owner, type_lookup) {
            Ok(resolved) => Some(resolved.qualified_name),
            Err(failure) => {
                diagnostics.push(type_resolution_diagnostic(
                    failure,
                    file.span_for_range(raw.name_node_range.clone()),
                    "field type",
                ));
                None
            }
        };
        let name = file
            .source
            .get(raw.name_node_range.clone())
            .unwrap_or("<unknown>")
            .to_owned();
        let confidence = if value_type.is_some() {
            ResolutionConfidence::Resolved
        } else {
            ResolutionConfidence::PartiallyResolved
        };
        fields.push(FieldDeclaration {
            declaration: IndexedDeclaration::Report(Box::new(JavaSymbolDefinitionOutput {
                symbol: JavaSymbolIdentityOutput {
                    kind: JavaSymbolKind::Field,
                    owner: raw.owner.clone(),
                    name: name.clone(),
                    descriptor: None,
                    qualified_name: format!("{}.{name}", raw.owner),
                },
                identifier_span: file.span_for_range(raw.name_node_range),
                declaration_span: file.span_for_range(raw.declaration_range),
                confidence,
            })),
            value_type,
        });
    }

    let mut methods = Vec::new();
    for raw in raw_methods {
        let file = &files[raw.file_index];
        let mut parameter_types = Vec::new();
        let mut parameter_descriptors = Vec::new();
        let mut complete = true;
        for raw_parameter in &raw.raw_parameter_types {
            match resolve_java_type_with_descriptor(
                raw_parameter,
                file,
                &raw.owner,
                type_lookup,
                false,
            ) {
                Ok((resolved, descriptor)) => {
                    parameter_types.push(resolved.qualified_name);
                    parameter_descriptors.push(descriptor);
                }
                Err(failure) => {
                    complete = false;
                    diagnostics.push(type_resolution_diagnostic(
                        failure,
                        file.span_for_range(raw.name_node_range.clone()),
                        "method parameter type",
                    ));
                }
            }
        }
        let return_resolution = resolve_java_type_with_descriptor(
            &raw.raw_return_type,
            file,
            &raw.owner,
            type_lookup,
            true,
        );
        let (return_type, return_descriptor) = match return_resolution {
            Ok((resolved, descriptor)) => (Some(resolved.qualified_name), Some(descriptor)),
            Err(failure) => {
                complete = false;
                diagnostics.push(type_resolution_diagnostic(
                    failure,
                    file.span_for_range(raw.name_node_range.clone()),
                    "method return type",
                ));
                (None, None)
            }
        };
        let descriptor = (complete && raw.raw_parameter_types.len() == parameter_descriptors.len())
            .then(|| {
                format!(
                    "({}){}",
                    parameter_descriptors.join(""),
                    return_descriptor.as_deref().unwrap_or("V")
                )
            });
        let qualified_name = descriptor.as_ref().map_or_else(
            || format!("{}.{}", raw.owner, raw.name),
            |descriptor| format!("{}.{}{descriptor}", raw.owner, raw.name),
        );
        methods.push(MethodDeclaration {
            declaration: IndexedDeclaration::Report(Box::new(JavaSymbolDefinitionOutput {
                symbol: JavaSymbolIdentityOutput {
                    kind: raw.kind,
                    owner: raw.owner,
                    name: raw.name,
                    descriptor,
                    qualified_name,
                },
                identifier_span: file.span_for_range(raw.name_node_range),
                declaration_span: file.span_for_range(raw.declaration_range),
                confidence: if complete {
                    ResolutionConfidence::Resolved
                } else {
                    ResolutionConfidence::Unresolved
                },
            })),
            parameter_types,
            return_type,
        });
    }

    fields.sort();
    methods.sort();
    (fields, methods, diagnostics)
}

fn collect_raw_members(
    file: &JavaSyntaxFile,
    file_index: usize,
    node: Node<'_>,
    depth: usize,
    enclosing_owner: Option<&str>,
    fields: &mut Vec<RawFieldDeclaration>,
    methods: &mut Vec<RawMethodDeclaration>,
) {
    if depth >= MAX_AST_WALK_DEPTH || is_nonsemantic_literal_or_comment(node.kind()) {
        return;
    }
    if is_type_declaration(node.kind()) {
        let Some(name_node) = declaration_name_node(node) else {
            return;
        };
        let Some(name) = file.text(name_node) else {
            return;
        };
        let owner = enclosing_owner.map_or_else(
            || qualify_name(&file.package_name, name),
            |parent| format!("{parent}${name}"),
        );
        if let Some(body) = node.child_by_field_name("body") {
            for member in named_children(body) {
                match member.kind() {
                    "field_declaration" | "constant_declaration" => {
                        collect_raw_field(file, file_index, &owner, member, fields);
                    }
                    "method_declaration" | "constructor_declaration" => {
                        collect_raw_method(file, file_index, &owner, member, methods);
                    }
                    "enum_constant" => {
                        if let Some(enum_name) = declaration_name_node(member) {
                            fields.push(RawFieldDeclaration {
                                owner: owner.clone(),
                                name_node_range: enum_name.byte_range(),
                                declaration_range: member.byte_range(),
                                raw_type: owner.clone(),
                                file_index,
                            });
                        }
                    }
                    _ => {}
                }
                collect_raw_members(
                    file,
                    file_index,
                    member,
                    depth + 1,
                    Some(&owner),
                    fields,
                    methods,
                );
            }
        }
        return;
    }
    for child in named_children(node) {
        collect_raw_members(
            file,
            file_index,
            child,
            depth + 1,
            enclosing_owner,
            fields,
            methods,
        );
    }
}

fn collect_raw_field(
    file: &JavaSyntaxFile,
    file_index: usize,
    owner: &str,
    node: Node<'_>,
    fields: &mut Vec<RawFieldDeclaration>,
) {
    let Some(type_node) = node.child_by_field_name("type") else {
        return;
    };
    let Some(raw_type) = file.text(type_node) else {
        return;
    };
    for declarator in named_children(node)
        .into_iter()
        .filter(|child| child.kind() == "variable_declarator")
    {
        if let Some(name_node) = declarator.child_by_field_name("name") {
            fields.push(RawFieldDeclaration {
                owner: owner.to_owned(),
                name_node_range: name_node.byte_range(),
                declaration_range: node.byte_range(),
                raw_type: raw_type.to_owned(),
                file_index,
            });
        }
    }
}

fn collect_raw_method(
    file: &JavaSyntaxFile,
    file_index: usize,
    owner: &str,
    node: Node<'_>,
    methods: &mut Vec<RawMethodDeclaration>,
) {
    let Some(name_node) = declaration_name_node(node) else {
        return;
    };
    let name = if node.kind() == "constructor_declaration" {
        "<init>".to_owned()
    } else {
        file.text(name_node).unwrap_or("<unknown>").to_owned()
    };
    let raw_return_type = if node.kind() == "constructor_declaration" {
        "void".to_owned()
    } else {
        node.child_by_field_name("type")
            .and_then(|type_node| file.text(type_node))
            .unwrap_or("<unresolved>")
            .to_owned()
    };
    let raw_parameter_types = node
        .child_by_field_name("parameters")
        .map_or_default(named_children)
        .into_iter()
        .filter_map(|parameter| raw_parameter_type(file, parameter))
        .collect();
    methods.push(RawMethodDeclaration {
        owner: owner.to_owned(),
        name,
        name_node_range: name_node.byte_range(),
        declaration_range: node.byte_range(),
        raw_parameter_types,
        raw_return_type,
        kind: if node.kind() == "constructor_declaration" {
            JavaSymbolKind::Constructor
        } else {
            JavaSymbolKind::Method
        },
        file_index,
    });
}
