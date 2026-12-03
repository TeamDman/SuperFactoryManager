use super::super::java_syntax::first_named_child;
use super::super::java_syntax::node_text;
use super::super::java_type_arguments::list_get_return_type;
use super::super::java_type_name::is_primitive_or_void;
use super::JavaAuditVisitor;
use std::collections::BTreeSet;
use tree_sitter_patched_arborium::Node;

impl JavaAuditVisitor<'_> {
    pub(super) fn resolve_expression_type(&self, node: Node<'_>) -> Option<String> {
        match node.kind() {
            "identifier" => {
                let name = node_text(node, self.source)?;
                self.scopes
                    .iter()
                    .rev()
                    .find_map(|scope| scope.get(name).cloned())
                    .or_else(|| {
                        self.classes
                            .last()
                            .and_then(|class| class.fields.get(name).cloned())
                    })
                    .or_else(|| self.resolve_type_name(name))
            }
            "object_creation_expression" => node
                .child_by_field_name("type")
                .and_then(|type_node| node_text(type_node, self.source))
                .and_then(|name| self.resolve_type_name(name)),
            "method_invocation" => self.resolve_method_invocation_return_type(node),
            "field_access" => {
                let field = node
                    .child_by_field_name("field")
                    .and_then(|field| node_text(field, self.source))?;
                let object = node.child_by_field_name("object")?;
                if object.kind() == "this" {
                    self.classes
                        .last()
                        .and_then(|class| class.fields.get(field).cloned())
                } else {
                    self.resolve_expression_type(object)
                        .and_then(|object_type| {
                            self.known_class_fields
                                .get(&object_type)
                                .and_then(|fields| fields.get(field).cloned())
                        })
                }
            }
            "scoped_identifier" => {
                node_text(node, self.source).and_then(|name| self.resolve_type_name(name))
            }
            "cast_expression" => node
                .child_by_field_name("type")
                .and_then(|type_node| node_text(type_node, self.source))
                .and_then(|name| self.resolve_type_name(name)),
            "parenthesized_expression" => first_named_child(node)
                .and_then(|expression| self.resolve_expression_type(expression)),
            "this" => self.classes.last().map(|class| class.owner.clone()),
            "decimal_integer_literal"
            | "hex_integer_literal"
            | "binary_integer_literal"
            | "octal_integer_literal" => Some("int".to_string()),
            "decimal_floating_point_literal" | "hex_floating_point_literal" => {
                Some("double".to_string())
            }
            "true" | "false" => Some("boolean".to_string()),
            "character_literal" => Some("char".to_string()),
            "string_literal" => Some("java.lang.String".to_string()),
            _ => None,
        }
    }

    fn resolve_method_invocation_return_type(&self, node: Node<'_>) -> Option<String> {
        let member = node
            .child_by_field_name("name")
            .and_then(|name| node_text(name, self.source))?;
        let owner = match node.child_by_field_name("object") {
            Some(object) => self.resolve_expression_type(object),
            None => self.classes.last().map(|class| class.owner.clone()),
        }?;
        list_get_return_type(&owner, member)
            .or_else(|| self.source_type_index.method_return_type(&owner, member))
    }

    pub(super) fn resolve_type_name(&self, raw_name: &str) -> Option<String> {
        let simple_name = raw_name
            .trim()
            .trim_end_matches("...")
            .trim_end_matches("[]")
            .split('<')
            .next()?
            .trim();
        if simple_name.is_empty() || simple_name == "var" {
            return None;
        }
        if is_primitive_or_void(simple_name) {
            return Some(simple_name.to_string());
        }
        if simple_name.contains('.') {
            return Some(simple_name.to_string());
        }
        if simple_name == "String" {
            return Some("java.lang.String".to_string());
        }
        if let Some(imported) = self.imports.direct.get(simple_name) {
            return Some(imported.clone());
        }
        let matching_rules = self
            .rules
            .deny_calls
            .iter()
            .map(|rule| rule.owner.as_str())
            .chain(
                self.rules
                    .permitted_callers
                    .iter()
                    .map(|rule| rule.owner.as_str()),
            )
            .filter(|owner| owner.rsplit('.').next() == Some(simple_name))
            .collect::<BTreeSet<_>>();
        if matching_rules.len() == 1 {
            return matching_rules.into_iter().next().map(ToOwned::to_owned);
        }
        for package in &self.imports.wildcards {
            let candidate = format!("{package}.{simple_name}");
            if self
                .rules
                .deny_calls
                .iter()
                .any(|rule| rule.owner == candidate)
                || self
                    .rules
                    .permitted_callers
                    .iter()
                    .any(|rule| rule.owner == candidate)
            {
                return Some(candidate);
            }
        }
        (!self.package_name.is_empty()).then(|| format!("{}.{}", self.package_name, simple_name))
    }

    pub(super) fn resolve_policy_owner(&self, name: &str) -> Option<String> {
        self.rules
            .deny_calls
            .iter()
            .map(|rule| rule.owner.as_str())
            .chain(
                self.rules
                    .permitted_callers
                    .iter()
                    .map(|rule| rule.owner.as_str()),
            )
            .any(|owner| owner == name)
            .then(|| name.to_string())
    }
}
