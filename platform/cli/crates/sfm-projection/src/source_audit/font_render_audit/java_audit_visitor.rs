mod audit_calls;
mod member_resolution;
mod type_resolution;

use super::audit_rules::AuditRules;
use super::caller::Caller;
use super::class_context::ClassContext;
use super::java_imports::JavaImports;
use super::java_imports::find_imports;
use super::java_imports::find_package_name;
use super::java_source_type_index::JavaSourceTypeIndex;
use super::java_syntax::declaration_name;
use super::java_syntax::declaration_superclass;
use super::java_syntax::first_error_node;
use super::java_syntax::is_type_declaration;
use super::java_syntax::method_declaration_signature;
use super::java_syntax::node_text;
use super::java_type_name::qualify_java_name;
use crate::source_audit::AuditRuleDiagnostic;
use crate::source_audit::BranchSourceAuditReport;
use crate::source_audit::SourceLineCount;
use crate::source_audit::SourceProblem;
use arborium_java::language as java_language;
use std::collections::BTreeMap;
use tree_sitter_patched_arborium::Node;
use tree_sitter_patched_arborium::Parser;

/// Audit a single Java source with a same-file return-type index.
///
/// Cross-source production auditing uses [`audit_java_font_render_surface_with_index`] instead.
#[cfg(test)]
pub fn audit_java_font_render_surface(
    report: &mut BranchSourceAuditReport,
    branch: &str,
    repo_path: &str,
    line_count: SourceLineCount,
    source: &str,
    rules: &AuditRules,
) -> eyre::Result<()> {
    let type_index = JavaSourceTypeIndex::build([source])?;
    audit_java_font_render_surface_with_index(
        report,
        branch,
        repo_path,
        line_count,
        source,
        rules,
        &type_index,
    )
}

/// # Errors
///
/// Returns an error if the Java source cannot be parsed with Arborium.
pub fn audit_java_font_render_surface_with_index(
    report: &mut BranchSourceAuditReport,
    branch: &str,
    repo_path: &str,
    line_count: SourceLineCount,
    source: &str,
    rules: &AuditRules,
    type_index: &JavaSourceTypeIndex,
) -> eyre::Result<()> {
    let mut parser = Parser::new();
    let language = java_language().into();
    parser
        .set_language(&language)
        .map_err(|error| eyre::eyre!("Failed to load Arborium Java grammar: {error}"))?;
    let tree = parser
        .parse(source, None)
        .ok_or_else(|| eyre::eyre!("Arborium did not produce a parse tree for {repo_path}"))?;
    if tree.root_node().has_error() {
        let error_node = first_error_node(tree.root_node()).unwrap_or(tree.root_node());
        report.push_problem(SourceProblem::audit_rule(
            branch,
            repo_path,
            line_count,
            error_node.start_position().row + 1,
            error_node.start_position().column + 1,
            AuditRuleDiagnostic::ParseFailure { parser: "Arborium" },
        ));
    }

    let package_name = find_package_name(tree.root_node(), source).unwrap_or_default();
    let imports = find_imports(tree.root_node(), source);
    let mut visitor = JavaAuditVisitor {
        report,
        branch,
        repo_path,
        line_count,
        source,
        rules,
        package_name,
        imports,
        classes: Vec::new(),
        known_class_fields: BTreeMap::new(),
        source_type_index: type_index,
        callers: Vec::new(),
        scopes: Vec::new(),
    };
    visitor.visit(tree.root_node());
    Ok(())
}

pub(super) struct JavaAuditVisitor<'a> {
    report: &'a mut BranchSourceAuditReport,
    branch: &'a str,
    repo_path: &'a str,
    line_count: SourceLineCount,
    source: &'a str,
    rules: &'a AuditRules,
    package_name: String,
    imports: JavaImports,
    classes: Vec<ClassContext>,
    known_class_fields: BTreeMap<String, BTreeMap<String, String>>,
    source_type_index: &'a JavaSourceTypeIndex,
    callers: Vec<Caller>,
    scopes: Vec<BTreeMap<String, String>>,
}

impl JavaAuditVisitor<'_> {
    fn visit(&mut self, node: Node<'_>) {
        match node.kind() {
            kind if is_type_declaration(kind) => self.visit_type_declaration(node),
            "method_declaration" | "constructor_declaration" => self.visit_method_declaration(node),
            "block" | "constructor_body" => self.visit_block(node),
            "local_variable_declaration" => self.visit_local_variable_declaration(node),
            "method_invocation" => {
                self.audit_method_invocation(node);
                self.visit_children(node);
            }
            "object_creation_expression" => {
                self.audit_object_creation(node);
                self.visit_children(node);
            }
            _ => self.visit_children(node),
        }
    }

    fn visit_type_declaration(&mut self, node: Node<'_>) {
        let Some(simple_name) = declaration_name(node, self.source) else {
            self.visit_children(node);
            return;
        };
        let owner = self.classes.last().map_or_else(
            || qualify_java_name(&self.package_name, &simple_name),
            |parent| format!("{}${simple_name}", parent.owner),
        );
        let fields = self.collect_fields(node);
        let superclass =
            declaration_superclass(node, self.source).and_then(|name| self.resolve_type_name(name));
        let declared_members = self.collect_declared_members(node);
        self.known_class_fields
            .insert(owner.clone(), fields.clone());
        self.classes.push(ClassContext {
            owner,
            superclass,
            fields,
            declared_members,
        });
        self.visit_children(node);
        let _ = self.classes.pop();
    }

    fn visit_method_declaration(&mut self, node: Node<'_>) {
        let Some(owner) = self.classes.last().map(|class| class.owner.clone()) else {
            self.visit_children(node);
            return;
        };
        let member = declaration_name(node, self.source).unwrap_or_else(|| "<init>".to_string());
        let parameters = self.method_parameters(node);
        let descriptor = self.method_descriptor(node, &parameters);
        let returns_value = node.kind() != "constructor_declaration"
            && node
                .child_by_field_name("type")
                .and_then(|type_node| node_text(type_node, self.source))
                .is_some_and(|return_type| return_type != "void");
        self.callers.push(Caller {
            owner,
            member,
            descriptor,
            declaration: method_declaration_signature(node, self.source)
                .unwrap_or_else(|| "void <unknown>()".to_owned()),
            returns_value,
        });
        self.scopes.push(parameters);
        self.visit_children(node);
        let _ = self.scopes.pop();
        let _ = self.callers.pop();
    }

    fn visit_block(&mut self, node: Node<'_>) {
        self.scopes.push(BTreeMap::new());
        self.visit_children(node);
        let _ = self.scopes.pop();
    }

    fn visit_local_variable_declaration(&mut self, node: Node<'_>) {
        let explicit_type = node
            .child_by_field_name("type")
            .and_then(|type_node| node_text(type_node, self.source))
            .and_then(|name| self.resolve_type_name(name));
        let mut cursor = node.walk();
        for declarator in node
            .named_children(&mut cursor)
            .filter(|child| child.kind() == "variable_declarator")
        {
            let value = declarator.child_by_field_name("value");
            if let Some(value) = value {
                self.visit(value);
            }
            let Some(name) = declarator
                .child_by_field_name("name")
                .and_then(|name| node_text(name, self.source))
            else {
                continue;
            };
            let variable_type = explicit_type
                .clone()
                .or_else(|| value.and_then(|expression| self.resolve_expression_type(expression)));
            if let (Some(scope), Some(variable_type)) = (self.scopes.last_mut(), variable_type) {
                scope.insert(name.to_string(), variable_type);
            }
        }
    }

    fn visit_children(&mut self, node: Node<'_>) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.visit(child);
        }
    }
}
