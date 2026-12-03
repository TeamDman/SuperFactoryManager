use super::java_imports::JavaImports;
use super::java_syntax::declaration_name;
use super::java_syntax::is_type_declaration;
use super::java_syntax::node_text;
use super::java_type_name::qualify_java_name;
use super::method_return_draft::MethodReturnDraft;
use std::collections::BTreeSet;
use tree_sitter_patched_arborium::Node;

pub(super) struct JavaSourceTypeCollector<'a> {
    pub(super) source: &'a str,
    pub(super) package_name: &'a str,
    pub(super) imports: &'a JavaImports,
    pub(super) type_owners: &'a mut BTreeSet<String>,
    pub(super) method_drafts: &'a mut Vec<MethodReturnDraft>,
    pub(super) owner_stack: Vec<String>,
}

impl JavaSourceTypeCollector<'_> {
    pub(super) fn visit(&mut self, node: Node<'_>) {
        if is_type_declaration(node.kind()) {
            self.visit_type_declaration(node);
        } else if node.kind() == "method_declaration" {
            self.collect_method_return(node);
        } else {
            self.visit_children(node);
        }
    }

    fn visit_type_declaration(&mut self, node: Node<'_>) {
        let Some(simple_name) = declaration_name(node, self.source) else {
            self.visit_children(node);
            return;
        };
        let owner = self.owner_stack.last().map_or_else(
            || qualify_java_name(self.package_name, &simple_name),
            |parent| format!("{parent}${simple_name}"),
        );
        self.type_owners.insert(owner.clone());
        self.owner_stack.push(owner);
        self.visit_children(node);
        let _ = self.owner_stack.pop();
    }

    fn collect_method_return(&mut self, node: Node<'_>) {
        let (Some(owner), Some(member), Some(raw_return_type)) = (
            self.owner_stack.last(),
            declaration_name(node, self.source),
            node.child_by_field_name("type")
                .and_then(|type_node| node_text(type_node, self.source)),
        ) else {
            return;
        };
        self.method_drafts.push(MethodReturnDraft {
            owner: owner.clone(),
            member,
            raw_return_type: raw_return_type.to_owned(),
            package_name: self.package_name.to_owned(),
            imports: self.imports.clone(),
        });
    }

    fn visit_children(&mut self, node: Node<'_>) {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.visit(child);
        }
    }
}
