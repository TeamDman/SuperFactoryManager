use super::super::audit_rules::wildcard_matches;
use super::super::call_rule::format_matched_call;
use super::super::call_rule::format_rule;
use super::super::caller::Caller;
use super::super::implicit_receiver_resolution::ImplicitReceiverResolution;
use super::super::java_syntax::node_text;
use super::super::java_type_name::simple_class_name;
use super::JavaAuditVisitor;
use crate::source_audit::AuditRuleDiagnostic;
use crate::source_audit::JavaCallSite;
use crate::source_audit::SourceProblem;
use tree_sitter_patched_arborium::Node;

impl JavaAuditVisitor<'_> {
    pub(super) fn audit_method_invocation(&mut self, node: Node<'_>) {
        let Some(member_node) = node.child_by_field_name("name") else {
            return;
        };
        let Some(member) = node_text(member_node, self.source) else {
            return;
        };
        let descriptor = self.invocation_descriptor(node);
        let object = node.child_by_field_name("object");
        let receiver = match object {
            Some(object) if matches!(object.kind(), "this" | "super") => {
                match self.resolve_this_call_receiver(member, descriptor.as_deref()) {
                    ImplicitReceiverResolution::Resolved(owner) => Some(owner),
                    ImplicitReceiverResolution::KnownNonPolicy => return,
                    ImplicitReceiverResolution::Unresolved => None,
                }
            }
            Some(object) => self.resolve_expression_type(object).or_else(|| {
                node_text(object, self.source).and_then(|name| self.resolve_policy_owner(name))
            }),
            None => match self.resolve_this_call_receiver(member, descriptor.as_deref()) {
                ImplicitReceiverResolution::Resolved(owner) => Some(owner),
                ImplicitReceiverResolution::KnownNonPolicy => return,
                ImplicitReceiverResolution::Unresolved => None,
            },
        };
        let receiver_expression = object
            .and_then(|object| node_text(object, self.source))
            .unwrap_or("<implicit-receiver>");
        let call_expression = node_text(node, self.source).unwrap_or(member);
        self.record_call(
            member_node,
            member,
            descriptor.as_deref(),
            receiver.as_deref(),
            receiver_expression,
            call_expression,
        );
    }

    pub(super) fn audit_object_creation(&mut self, node: Node<'_>) {
        let Some(type_node) = node.child_by_field_name("type") else {
            return;
        };
        let descriptor = self.invocation_descriptor(node);
        let receiver =
            node_text(type_node, self.source).and_then(|name| self.resolve_type_name(name));
        let receiver_expression = node_text(type_node, self.source).unwrap_or("<unknown-type>");
        let call_expression = node_text(node, self.source).unwrap_or(receiver_expression);
        self.record_call(
            type_node,
            "<init>",
            descriptor.as_deref(),
            receiver.as_deref(),
            receiver_expression,
            call_expression,
        );
    }

    fn record_call(
        &mut self,
        location: Node<'_>,
        member: &str,
        descriptor: Option<&str>,
        receiver: Option<&str>,
        receiver_expression: &str,
        call_expression: &str,
    ) {
        let Some(suspicious_rule) = self
            .rules
            .deny_calls
            .iter()
            .find(|rule| wildcard_matches(member, &rule.member))
        else {
            return;
        };
        let caller = self.callers.last().cloned().unwrap_or_else(|| Caller {
            owner: self
                .classes
                .last()
                .map_or_else(|| "<top-level>".to_string(), |class| class.owner.clone()),
            member: "<initializer>".to_string(),
            descriptor: None,
            declaration: "void <initializer>()".to_owned(),
            returns_value: false,
        });
        if self.rules.is_permitted_caller(&caller) {
            return;
        }
        let line = location.start_position().row + 1;
        let column = location.start_position().column + 1;
        let call_site = JavaCallSite {
            class_name: simple_class_name(&caller.owner),
            method_declaration: caller.declaration.clone(),
            method_returns_value: caller.returns_value,
            receiver_expression: receiver_expression.to_owned(),
            member: member.to_owned(),
            call_expression: call_expression.to_owned(),
        };
        if let Some(owner) = receiver {
            let Some(rule) = self.rules.denied_rule(owner, member, descriptor) else {
                return;
            };
            self.report.push_problem(SourceProblem::audit_rule(
                self.branch,
                self.repo_path,
                self.line_count,
                line,
                column,
                AuditRuleDiagnostic::Violation {
                    rule: format_rule(rule),
                    forbidden_call: format_matched_call(owner, member, descriptor, rule),
                    call_site,
                },
            ));
        } else {
            self.report.push_problem(SourceProblem::audit_rule(
                self.branch,
                self.repo_path,
                self.line_count,
                line,
                column,
                AuditRuleDiagnostic::UnresolvedCall {
                    rule: format_rule(suspicious_rule),
                    call_site,
                },
            ));
        }
    }
}
