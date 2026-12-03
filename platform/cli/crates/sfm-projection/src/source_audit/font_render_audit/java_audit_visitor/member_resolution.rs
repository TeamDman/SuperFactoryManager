use super::super::declared_member::DeclaredMember;
use super::super::implicit_receiver_resolution::ImplicitReceiverResolution;
use super::super::java_descriptor::descriptor_matches;
use super::super::java_descriptor::java_type_descriptor;
use super::super::java_syntax::declaration_name;
use super::super::java_syntax::node_text;
use super::JavaAuditVisitor;
use std::collections::BTreeMap;
use tree_sitter_patched_arborium::Node;

impl JavaAuditVisitor<'_> {
    pub(super) fn collect_fields(&self, node: Node<'_>) -> BTreeMap<String, String> {
        let mut fields = BTreeMap::new();
        let Some(body) = node.child_by_field_name("body") else {
            return fields;
        };
        let mut cursor = body.walk();
        for declaration in body
            .named_children(&mut cursor)
            .filter(|child| child.kind() == "field_declaration")
        {
            let Some(type_name) = declaration
                .child_by_field_name("type")
                .and_then(|type_node| node_text(type_node, self.source))
                .and_then(|name| self.resolve_type_name(name))
            else {
                continue;
            };
            let mut declaration_cursor = declaration.walk();
            for declarator in declaration
                .named_children(&mut declaration_cursor)
                .filter(|child| child.kind() == "variable_declarator")
            {
                if let Some(name) = declarator
                    .child_by_field_name("name")
                    .and_then(|name| node_text(name, self.source))
                {
                    fields.insert(name.to_string(), type_name.clone());
                }
            }
        }
        fields
    }

    pub(super) fn collect_declared_members(&self, node: Node<'_>) -> Vec<DeclaredMember> {
        let Some(body) = node.child_by_field_name("body") else {
            return Vec::new();
        };
        let mut cursor = body.walk();
        body.named_children(&mut cursor)
            .filter(|member| {
                matches!(
                    member.kind(),
                    "method_declaration" | "constructor_declaration"
                )
            })
            .map(|member| {
                let parameters = self.method_parameters(member);
                DeclaredMember {
                    name: declaration_name(member, self.source)
                        .unwrap_or_else(|| "<init>".to_string()),
                    descriptor: self.method_descriptor(member, &parameters),
                }
            })
            .collect()
    }

    pub(super) fn resolve_this_call_receiver(
        &self,
        member: &str,
        descriptor: Option<&str>,
    ) -> ImplicitReceiverResolution {
        let Some(class) = self.classes.last() else {
            return ImplicitReceiverResolution::Unresolved;
        };
        let declared_members = class
            .declared_members
            .iter()
            .filter(|candidate| candidate.name == member)
            .collect::<Vec<_>>();
        if declared_members.is_empty() {
            return class.superclass.clone().map_or(
                ImplicitReceiverResolution::Unresolved,
                ImplicitReceiverResolution::Resolved,
            );
        }
        let Some(descriptor) = descriptor else {
            return ImplicitReceiverResolution::Unresolved;
        };
        if declared_members.iter().any(|candidate| {
            candidate
                .descriptor
                .as_deref()
                .is_some_and(|candidate_descriptor| {
                    descriptor_matches(candidate_descriptor, Some(descriptor))
                })
        }) {
            return self
                .rules
                .denied_rule(&class.owner, member, Some(descriptor))
                .map_or(ImplicitReceiverResolution::KnownNonPolicy, |rule| {
                    ImplicitReceiverResolution::Resolved(rule.owner.clone())
                });
        }
        if declared_members
            .iter()
            .any(|candidate| candidate.descriptor.is_none())
        {
            return ImplicitReceiverResolution::Unresolved;
        }
        class.superclass.clone().map_or(
            ImplicitReceiverResolution::Unresolved,
            ImplicitReceiverResolution::Resolved,
        )
    }

    pub(super) fn method_parameters(&self, node: Node<'_>) -> BTreeMap<String, String> {
        let mut parameters = BTreeMap::new();
        let Some(parameter_list) = node.child_by_field_name("parameters") else {
            return parameters;
        };
        let mut cursor = parameter_list.walk();
        for parameter in parameter_list.named_children(&mut cursor) {
            if !matches!(parameter.kind(), "formal_parameter" | "spread_parameter") {
                continue;
            }
            let Some(name) = parameter
                .child_by_field_name("name")
                .and_then(|name| node_text(name, self.source))
            else {
                continue;
            };
            let Some(type_name) = parameter
                .child_by_field_name("type")
                .and_then(|type_node| node_text(type_node, self.source))
                .and_then(|type_name| self.resolve_type_name(type_name))
            else {
                continue;
            };
            parameters.insert(name.to_string(), type_name);
        }
        parameters
    }

    pub(super) fn method_descriptor(
        &self,
        node: Node<'_>,
        parameters: &BTreeMap<String, String>,
    ) -> Option<String> {
        let return_type = if node.kind() == "constructor_declaration" {
            Some("V".to_string())
        } else {
            node.child_by_field_name("type")
                .and_then(|type_node| node_text(type_node, self.source))
                .and_then(java_type_descriptor)
        }?;
        let parameter_list = node.child_by_field_name("parameters")?;
        let mut descriptors = String::new();
        let mut cursor = parameter_list.walk();
        for parameter in parameter_list.named_children(&mut cursor) {
            let name = parameter
                .child_by_field_name("name")
                .and_then(|name| node_text(name, self.source))?;
            descriptors.push_str(&java_type_descriptor(parameters.get(name)?)?);
        }
        Some(format!("({descriptors}){return_type}"))
    }

    pub(super) fn invocation_descriptor(&self, node: Node<'_>) -> Option<String> {
        let arguments = node.child_by_field_name("arguments")?;
        let mut descriptor = String::from("(");
        let mut cursor = arguments.walk();
        for argument in arguments.named_children(&mut cursor) {
            descriptor.push_str(&java_type_descriptor(
                &self.resolve_expression_type(argument)?,
            )?);
        }
        descriptor.push(')');
        Some(descriptor)
    }
}
