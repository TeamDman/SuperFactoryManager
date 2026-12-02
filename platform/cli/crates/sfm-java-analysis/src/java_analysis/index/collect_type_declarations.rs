use super::MAX_AST_WALK_DEPTH;
use super::indexed_declaration::IndexedDeclaration;
use super::type_declaration::TypeDeclaration;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use crate::java_analysis::JavaSymbolIdentityOutput;
use crate::java_analysis::JavaSymbolKind;
use crate::java_analysis::ResolutionConfidence;
use crate::java_analysis::syntax::JavaSyntaxFile;
use crate::java_analysis::syntax::declaration_name_node;
use crate::java_analysis::syntax::is_nonsemantic_literal_or_comment;
use crate::java_analysis::syntax::is_type_declaration;
use crate::java_analysis::syntax::named_children;
use tree_sitter_patched_arborium::Node;

pub(super) const fn is_type_kind(kind: JavaSymbolKind) -> bool {
    matches!(
        kind,
        JavaSymbolKind::Class
            | JavaSymbolKind::Interface
            | JavaSymbolKind::Enum
            | JavaSymbolKind::Record
            | JavaSymbolKind::Annotation
    )
}

pub(super) fn collect_type_declarations(files: &[JavaSyntaxFile]) -> Vec<TypeDeclaration> {
    let mut declarations = Vec::new();
    for file in files {
        collect_type_declarations_from_node(
            file,
            file.tree.root_node(),
            0,
            None,
            &mut declarations,
        );
    }
    declarations.sort();
    declarations
}

fn collect_type_declarations_from_node(
    file: &JavaSyntaxFile,
    node: Node<'_>,
    depth: usize,
    enclosing_owner: Option<&str>,
    declarations: &mut Vec<TypeDeclaration>,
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
        let qualified_name = enclosing_owner.map_or_else(
            || qualify_name(&file.package_name, name),
            |owner| format!("{owner}${name}"),
        );
        let owner = enclosing_owner.map_or_else(|| file.package_name.clone(), ToOwned::to_owned);
        declarations.push(TypeDeclaration {
            declaration: IndexedDeclaration::Report(Box::new(JavaSymbolDefinitionOutput {
                symbol: JavaSymbolIdentityOutput {
                    kind: java_type_kind(node.kind()),
                    owner,
                    name: name.to_owned(),
                    descriptor: None,
                    qualified_name: qualified_name.clone(),
                },
                identifier_span: file.span(name_node),
                declaration_span: file.span(node),
                confidence: ResolutionConfidence::Resolved,
            })),
        });
        for child in named_children(node) {
            collect_type_declarations_from_node(
                file,
                child,
                depth + 1,
                Some(&qualified_name),
                declarations,
            );
        }
        return;
    }
    for child in named_children(node) {
        collect_type_declarations_from_node(file, child, depth + 1, enclosing_owner, declarations);
    }
}

fn java_type_kind(kind: &str) -> JavaSymbolKind {
    match kind {
        "interface_declaration" => JavaSymbolKind::Interface,
        "enum_declaration" => JavaSymbolKind::Enum,
        "record_declaration" => JavaSymbolKind::Record,
        "annotation_type_declaration" => JavaSymbolKind::Annotation,
        _ => JavaSymbolKind::Class,
    }
}

pub(super) fn qualify_name(package: &str, simple_name: &str) -> String {
    if package.is_empty() {
        simple_name.to_owned()
    } else {
        format!("{package}.{simple_name}")
    }
}
