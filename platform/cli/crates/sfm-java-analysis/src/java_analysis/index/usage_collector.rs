use super::MAX_AST_WALK_DEPTH;
use super::collect_type_declarations::qualify_name;
use super::collected_file_usages::CollectedFileUsages;
use super::field_declaration::FieldDeclaration;
use super::java_index_model::JavaIndexModel;
use super::local_binding::LocalBinding;
use super::member_resolution_failure::MemberResolutionFailure;
use super::method_declaration::MethodDeclaration;
use super::resolve_java_type::resolve_java_type;
use super::resolve_java_type::resolve_qualified_candidate;
use super::resolve_java_type::type_resolution_diagnostic;
use super::resolved_type::ResolvedType;
use super::type_resolution_failure::TypeResolutionFailure;
use crate::cancellation::CancellationToken;
use crate::java_analysis::DiagnosticSeverity;
use crate::java_analysis::JavaAnalysisDiagnosticOutput;
use crate::java_analysis::JavaSourceSpanOutput;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use crate::java_analysis::JavaSymbolIdentityOutput;
use crate::java_analysis::JavaSymbolKind;
use crate::java_analysis::JavaSymbolUsageOutput;
use crate::java_analysis::JavaUsageKind;
use crate::java_analysis::ResolutionConfidence;
use crate::java_analysis::syntax::JavaSyntaxFile;
use crate::java_analysis::syntax::declaration_name_node;
use crate::java_analysis::syntax::first_named_child;
use crate::java_analysis::syntax::is_nonsemantic_literal_or_comment;
use crate::java_analysis::syntax::is_type_declaration;
use crate::java_analysis::syntax::named_children;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use tree_sitter_patched_arborium::Node;

struct UsageCollector<'a> {
    model: &'a JavaIndexModel,
    file_index: usize,
    owners: Vec<String>,
    callable_scopes: Vec<String>,
    scopes: Vec<BTreeMap<String, LocalBinding>>,
    usages: BTreeSet<JavaSymbolUsageOutput>,
    diagnostics: BTreeSet<JavaAnalysisDiagnosticOutput>,
    local_definitions: Vec<JavaSymbolDefinitionOutput>,
    selected_targets: Option<&'a BTreeSet<JavaSymbolIdentityOutput>>,
    usage_limit: Option<usize>,
    diagnostic_limit: Option<usize>,
    discarded_usage_candidates: u64,
    cancellation_token: Option<&'a CancellationToken>,
    visited_nodes: usize,
    walk_depth: usize,
    cancelled: bool,
}

impl UsageCollector<'_> {
    fn file(&self) -> &JavaSyntaxFile {
        &self.model.files[self.file_index]
    }

    fn record_usage(&mut self, usage: JavaSymbolUsageOutput) {
        if self
            .selected_targets
            .is_some_and(|targets| !targets.contains(&usage.target))
        {
            return;
        }
        if self.usages.contains(&usage) {
            return;
        }
        if self
            .usage_limit
            .is_none_or(|limit| self.usages.len() < limit)
        {
            self.usages.insert(usage);
            return;
        }
        let replace_largest = self.usages.last().is_some_and(|largest| usage < *largest);
        if replace_largest {
            self.usages.pop_last();
            self.usages.insert(usage);
        }
        self.discarded_usage_candidates = self.discarded_usage_candidates.saturating_add(1);
    }

    fn record_diagnostic(&mut self, diagnostic: JavaAnalysisDiagnosticOutput) {
        if self.diagnostics.contains(&diagnostic) {
            return;
        }
        if self
            .diagnostic_limit
            .is_none_or(|limit| self.diagnostics.len() < limit)
        {
            self.diagnostics.insert(diagnostic);
            return;
        }
        let replace_largest = self
            .diagnostics
            .last()
            .is_some_and(|largest| diagnostic < *largest);
        if replace_largest {
            self.diagnostics.pop_last();
            self.diagnostics.insert(diagnostic);
        }
    }

    fn collect_import_usages(&mut self) {
        let direct_imports = self
            .file()
            .imports
            .direct_types
            .values()
            .flatten()
            .cloned()
            .collect::<Vec<_>>();
        for import in direct_imports {
            match resolve_qualified_candidate(
                &import.qualified_name,
                self.file(),
                &self.model.resolution.type_lookup,
            ) {
                Ok(resolved) => {
                    self.record_type_indices(
                        &resolved.source_indices,
                        JavaUsageKind::Import,
                        &import.span,
                        ResolutionConfidence::Resolved,
                    );
                }
                Err(failure) => {
                    self.record_type_ambiguity(&failure, JavaUsageKind::Import, &import.span);
                    self.record_diagnostic(type_resolution_diagnostic(
                        failure,
                        import.span,
                        "imported type",
                    ));
                }
            }
        }

        let static_imports = self.file().imports.static_members.clone();
        for import in static_imports {
            if let Ok(owner) = resolve_qualified_candidate(
                &import.owner,
                self.file(),
                &self.model.resolution.type_lookup,
            ) {
                self.record_type_indices(
                    &owner.source_indices,
                    JavaUsageKind::Import,
                    &import.owner_span,
                    ResolutionConfidence::Resolved,
                );
            }
            let fields = self
                .visible_fields(&import.owner, &import.member)
                .into_iter()
                .map(|field| field.symbol().clone())
                .collect::<Vec<_>>();
            for target in fields {
                self.record_usage(JavaSymbolUsageOutput {
                    target,
                    kind: JavaUsageKind::Import,
                    span: import.member_span.clone(),
                    confidence: ResolutionConfidence::Resolved,
                });
            }
            let methods = self
                .visible_methods(&import.owner, &import.member)
                .into_iter()
                .map(|method| method.symbol().clone())
                .collect::<Vec<_>>();
            let confidence = if methods.len() == 1 {
                ResolutionConfidence::Resolved
            } else {
                ResolutionConfidence::PartiallyResolved
            };
            for target in methods {
                self.record_usage(JavaSymbolUsageOutput {
                    target,
                    kind: JavaUsageKind::Import,
                    span: import.member_span.clone(),
                    confidence,
                });
            }
        }
    }

    fn visit(&mut self, node: Node<'_>) {
        if self.cancelled || self.walk_depth >= MAX_AST_WALK_DEPTH {
            return;
        }
        self.visited_nodes = self.visited_nodes.saturating_add(1);
        if self.visited_nodes.is_multiple_of(256)
            && self
                .cancellation_token
                .is_some_and(CancellationToken::is_cancelled)
        {
            self.cancelled = true;
            return;
        }
        if is_nonsemantic_literal_or_comment(node.kind()) {
            return;
        }
        self.walk_depth += 1;
        match node.kind() {
            "package_declaration" | "import_declaration" => {}
            kind if is_type_declaration(kind) => self.visit_type_declaration(node),
            "method_declaration" | "constructor_declaration" => self.visit_callable(node),
            "block" | "constructor_body" => self.visit_scope(node),
            "local_variable_declaration" => self.visit_local_variable(node),
            "enhanced_for_statement" => self.visit_enhanced_for(node),
            "catch_clause" => self.visit_catch_clause(node),
            "marker_annotation" | "annotation" => self.visit_annotation(node),
            "object_creation_expression" => self.visit_object_creation(node),
            "field_access" => self.visit_field_access(node),
            "method_invocation" => self.visit_method_invocation(node),
            "method_reference" => self.visit_method_reference(node),
            "scoped_identifier" => self.visit_qualified_expression_name(node),
            "type_identifier" | "scoped_type_identifier" => {
                self.visit_type_reference(node);
            }
            "identifier" => self.visit_unqualified_identifier(node),
            _ => self.visit_children(node),
        }
        self.walk_depth -= 1;
    }

    fn visit_type_declaration(&mut self, node: Node<'_>) {
        let Some(name_node) = declaration_name_node(node) else {
            self.visit_children(node);
            return;
        };
        let Some(name) = self.file().text(name_node) else {
            self.visit_children(node);
            return;
        };
        let owner = self.owners.last().map_or_else(
            || qualify_name(&self.file().package_name, name),
            |parent| format!("{parent}${name}"),
        );
        self.owners.push(owner);
        for child in named_children(node) {
            if child.byte_range() != name_node.byte_range() {
                self.visit(child);
            }
        }
        let _ = self.owners.pop();
    }

    fn visit_callable(&mut self, node: Node<'_>) {
        let callable_name = node
            .child_by_field_name("name")
            .and_then(|name| self.file().text(name))
            .unwrap_or("<anonymous>");
        let owner = self
            .owners
            .last()
            .cloned()
            .unwrap_or_else(|| self.file().report_path.clone());
        self.callable_scopes
            .push(format!("{owner}#{callable_name}@{}", node.start_byte()));
        self.scopes.push(BTreeMap::new());
        if let Some(parameters) = node.child_by_field_name("parameters") {
            for parameter in named_children(parameters) {
                self.register_typed_binding(parameter, JavaSymbolKind::Parameter);
            }
        }
        self.visit_children(node);
        let _ = self.scopes.pop();
        let _ = self.callable_scopes.pop();
    }

    fn visit_scope(&mut self, node: Node<'_>) {
        self.scopes.push(BTreeMap::new());
        self.visit_children(node);
        let _ = self.scopes.pop();
    }

    fn visit_local_variable(&mut self, node: Node<'_>) {
        if let Some(type_node) = node.child_by_field_name("type") {
            self.visit(type_node);
        }
        let raw_type = node
            .child_by_field_name("type")
            .and_then(|type_node| self.file().text(type_node))
            .and_then(|raw_type| self.resolve_type(raw_type).ok())
            .map(|resolved| resolved.qualified_name);
        for declarator in named_children(node)
            .into_iter()
            .filter(|child| child.kind() == "variable_declarator")
        {
            if let Some(value) = declarator.child_by_field_name("value") {
                self.visit(value);
            }
            let Some(name_node) = declarator.child_by_field_name("name") else {
                continue;
            };
            let Some(name) = self.file().text(name_node).map(ToOwned::to_owned) else {
                continue;
            };
            let value_type = raw_type.clone().or_else(|| {
                declarator
                    .child_by_field_name("value")
                    .and_then(|value| self.expression_type(value, self.walk_depth))
            });
            self.register_binding(
                name,
                name_node,
                declarator,
                value_type,
                JavaSymbolKind::LocalVariable,
            );
        }
    }

    fn visit_enhanced_for(&mut self, node: Node<'_>) {
        self.scopes.push(BTreeMap::new());
        self.register_typed_binding(node, JavaSymbolKind::LocalVariable);
        self.visit_children(node);
        let _ = self.scopes.pop();
    }

    fn visit_catch_clause(&mut self, node: Node<'_>) {
        self.scopes.push(BTreeMap::new());
        if let Some(parameter) = node.child_by_field_name("parameter") {
            self.register_typed_binding(parameter, JavaSymbolKind::LocalVariable);
        }
        self.visit_children(node);
        let _ = self.scopes.pop();
    }

    fn register_typed_binding(&mut self, node: Node<'_>, kind: JavaSymbolKind) {
        let Some(type_node) = node.child_by_field_name("type") else {
            return;
        };
        self.visit(type_node);
        let value_type = self
            .file()
            .text(type_node)
            .and_then(|raw_type| self.resolve_type(raw_type).ok())
            .map(|resolved| resolved.qualified_name);
        let Some(name_node) = node.child_by_field_name("name") else {
            return;
        };
        let Some(name) = self.file().text(name_node).map(ToOwned::to_owned) else {
            return;
        };
        self.register_binding(name, name_node, node, value_type, kind);
    }

    fn register_binding(
        &mut self,
        name: String,
        name_node: Node<'_>,
        declaration_node: Node<'_>,
        value_type: Option<String>,
        kind: JavaSymbolKind,
    ) {
        let identifier_span = self.file().span(name_node);
        let lexical_owner = self
            .callable_scopes
            .last()
            .or_else(|| self.owners.last())
            .cloned()
            .unwrap_or_else(|| self.file().report_path.clone());
        let qualified_name = format!(
            "{}#{}@{}",
            self.file().report_path,
            name,
            identifier_span.start_byte
        );
        let definition = JavaSymbolDefinitionOutput {
            symbol: JavaSymbolIdentityOutput {
                kind,
                owner: lexical_owner,
                name: name.clone(),
                descriptor: Some(format!("@{}", identifier_span.start_byte)),
                qualified_name,
            },
            identifier_span: identifier_span.clone(),
            declaration_span: self.file().span(declaration_node),
            confidence: ResolutionConfidence::Resolved,
        };
        self.record_usage(JavaSymbolUsageOutput {
            target: definition.symbol.clone(),
            kind: JavaUsageKind::Declaration,
            span: identifier_span,
            confidence: ResolutionConfidence::Resolved,
        });
        self.local_definitions.push(definition.clone());
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(
                name,
                LocalBinding {
                    value_type,
                    definition,
                },
            );
        }
    }

    fn visit_annotation(&mut self, node: Node<'_>) {
        let Some(name_node) = node
            .child_by_field_name("name")
            .or_else(|| named_children(node).into_iter().next())
        else {
            self.visit_children(node);
            return;
        };
        let Some(raw_type) = self.file().text(name_node) else {
            self.visit_children(node);
            return;
        };
        let span = self.file().span(name_node);
        match self.resolve_type(raw_type.trim_start_matches('@')) {
            Ok(resolved) => self.record_type_indices(
                &resolved.source_indices,
                JavaUsageKind::TypeReference,
                &span,
                ResolutionConfidence::Resolved,
            ),
            Err(failure) => {
                self.record_type_ambiguity(&failure, JavaUsageKind::TypeReference, &span);
                self.record_diagnostic(type_resolution_diagnostic(
                    failure,
                    span,
                    "annotation type",
                ));
            }
        }
        for child in named_children(node) {
            if child.byte_range() != name_node.byte_range() {
                self.visit(child);
            }
        }
    }

    fn visit_type_reference(&mut self, node: Node<'_>) {
        if node.kind() == "type_identifier"
            && node
                .parent()
                .is_some_and(|parent| parent.kind() == "scoped_type_identifier")
        {
            return;
        }
        let Some(raw_type) = self.file().text(node) else {
            return;
        };
        let span = self.file().span(node);
        match self.resolve_type(raw_type) {
            Ok(resolved) => self.record_type_indices(
                &resolved.source_indices,
                JavaUsageKind::TypeReference,
                &span,
                ResolutionConfidence::Resolved,
            ),
            Err(failure) => {
                self.record_type_ambiguity(&failure, JavaUsageKind::TypeReference, &span);
                self.record_diagnostic(type_resolution_diagnostic(failure, span, "type reference"));
            }
        }
        self.visit_children(node);
    }

    fn visit_field_access(&mut self, node: Node<'_>) {
        if let Some(resolved) = self.resolve_qualified_type_expression(node) {
            let span = self.file().span(node);
            self.record_type_indices(
                &resolved.source_indices,
                JavaUsageKind::TypeReference,
                &span,
                ResolutionConfidence::Resolved,
            );
            return;
        }
        let Some(field_node) = node.child_by_field_name("field") else {
            self.visit_children(node);
            return;
        };
        let Some(name) = self.file().text(field_node).map(ToOwned::to_owned) else {
            self.visit_children(node);
            return;
        };
        let owner = node.child_by_field_name("object").and_then(|object| {
            if object.kind() == "this" {
                self.owners.last().cloned()
            } else {
                self.expression_type(object, self.walk_depth)
            }
        });
        if let Some(owner) = owner {
            self.record_field_reference(&owner, &name, field_node, false);
        }
        for child in named_children(node) {
            if child.byte_range() != field_node.byte_range() {
                self.visit(child);
            }
        }
    }

    fn visit_qualified_expression_name(&mut self, node: Node<'_>) {
        let Some(resolved) = self.resolve_qualified_type_expression(node) else {
            self.visit_children(node);
            return;
        };
        let span = self.file().span(node);
        self.record_type_indices(
            &resolved.source_indices,
            JavaUsageKind::TypeReference,
            &span,
            ResolutionConfidence::Resolved,
        );
    }

    fn visit_object_creation(&mut self, node: Node<'_>) {
        let Some(type_node) = node.child_by_field_name("type") else {
            self.visit_children(node);
            return;
        };
        let Some(raw_type) = self.file().text(type_node).map(ToOwned::to_owned) else {
            self.visit_children(node);
            return;
        };
        let span = self.file().span(type_node);
        match self.resolve_type(&raw_type) {
            Ok(resolved) => {
                let owner = resolved.qualified_name;
                let arguments = node
                    .child_by_field_name("arguments")
                    .map_or_default(named_children);
                let argument_types = arguments
                    .iter()
                    .map(|argument| self.expression_type(*argument, self.walk_depth))
                    .collect::<Vec<_>>();
                let all_arguments_resolved = argument_types.iter().all(Option::is_some);
                let declared_constructors = self.visible_methods(&owner, "<init>");
                let mut candidates = declared_constructors
                    .iter()
                    .copied()
                    .filter(|method| method.parameter_types.len() == argument_types.len())
                    .collect::<Vec<_>>();
                if all_arguments_resolved {
                    candidates.retain(|method| {
                        method.parameter_types.iter().zip(&argument_types).all(
                            |(parameter, argument)| {
                                argument
                                    .as_deref()
                                    .is_some_and(|argument| java_types_match(parameter, argument))
                            },
                        )
                    });
                }
                candidates.sort_by(|left, right| left.declaration.cmp(&right.declaration));
                candidates.dedup_by(|left, right| left.declaration == right.declaration);
                match candidates.as_slice() {
                    [constructor] => self.record_usage(JavaSymbolUsageOutput {
                        target: constructor.symbol().clone(),
                        kind: JavaUsageKind::Invocation,
                        span: span.clone(),
                        confidence: if all_arguments_resolved {
                            ResolutionConfidence::Resolved
                        } else {
                            ResolutionConfidence::PartiallyResolved
                        },
                    }),
                    [] if declared_constructors.is_empty() => self.record_type_indices(
                        &resolved.source_indices,
                        JavaUsageKind::TypeReference,
                        &span,
                        ResolutionConfidence::Resolved,
                    ),
                    [] => self.push_member_diagnostic(
                        &MemberResolutionFailure::Unresolved,
                        "<init>",
                        span.clone(),
                    ),
                    _ => {
                        let failure = MemberResolutionFailure::Ambiguous(
                            candidates
                                .iter()
                                .map(|method| method.symbol().clone())
                                .collect(),
                        );
                        self.record_member_ambiguity(&failure, JavaUsageKind::Invocation, &span);
                        self.push_member_diagnostic(&failure, "<init>", span.clone());
                    }
                }
            }
            Err(failure) => {
                self.record_type_ambiguity(&failure, JavaUsageKind::TypeReference, &span);
                self.record_diagnostic(type_resolution_diagnostic(
                    failure,
                    span.clone(),
                    "constructed type",
                ));
            }
        }
        for child in named_children(node) {
            if child.byte_range() != type_node.byte_range() {
                self.visit(child);
            }
        }
    }

    fn visit_unqualified_identifier(&mut self, node: Node<'_>) {
        if Self::is_nonreference_identifier(node) {
            return;
        }
        let Some(name) = self.file().text(node).map(ToOwned::to_owned) else {
            return;
        };
        if let Some(binding) = self.lookup_local(&name).cloned() {
            self.record_usage(JavaSymbolUsageOutput {
                target: binding.definition.symbol,
                kind: JavaUsageKind::LocalReference,
                span: self.file().span(node),
                confidence: ResolutionConfidence::Resolved,
            });
            return;
        }
        if let Some(owner) = self.owners.last().cloned()
            && self.visible_fields(&owner, &name).len() == 1
        {
            self.record_field_reference(&owner, &name, node, false);
            return;
        }
        let static_owners = self
            .file()
            .imports
            .static_members
            .iter()
            .filter(|import| import.member == name)
            .map(|import| import.owner.clone())
            .chain(self.file().imports.static_wildcard_owners.iter().cloned())
            .collect::<BTreeSet<_>>();
        let candidates = static_owners
            .iter()
            .flat_map(|owner| self.visible_fields(owner, &name))
            .collect::<Vec<_>>();
        match candidates.as_slice() {
            [field] => {
                self.record_usage(JavaSymbolUsageOutput {
                    target: field.symbol().clone(),
                    kind: JavaUsageKind::FieldReference,
                    span: self.file().span(node),
                    confidence: ResolutionConfidence::Resolved,
                });
                return;
            }
            [] => {}
            _ => {
                let span = self.file().span(node);
                let failure = MemberResolutionFailure::Ambiguous(
                    candidates
                        .iter()
                        .map(|field| field.symbol().clone())
                        .collect(),
                );
                self.record_member_ambiguity(&failure, JavaUsageKind::FieldReference, &span);
                self.push_member_diagnostic(&failure, &name, span);
                return;
            }
        }

        // Arborium represents `TypeName.member()` and `TypeName.FIELD` with an
        // ordinary identifier as the receiver. Resolve that receiver as a type
        // only after local/field lookup has failed, so wildcard package imports
        // retain exact jump-to-definition spans without guessing at variables.
        if Self::is_receiver_identifier(node) {
            let span = self.file().span(node);
            match self.resolve_type(&name) {
                Ok(resolved) => self.record_type_indices(
                    &resolved.source_indices,
                    JavaUsageKind::TypeReference,
                    &span,
                    ResolutionConfidence::Resolved,
                ),
                Err(
                    failure @ (TypeResolutionFailure::Ambiguous { .. }
                    | TypeResolutionFailure::Inaccessible { .. }),
                ) => {
                    self.record_type_ambiguity(&failure, JavaUsageKind::TypeReference, &span);
                    self.record_diagnostic(type_resolution_diagnostic(
                        failure,
                        span,
                        "receiver type",
                    ));
                }
                Err(TypeResolutionFailure::Unresolved(_)) => {}
            }
        }
    }

    fn visit_method_invocation(&mut self, node: Node<'_>) {
        let Some(name_node) = node.child_by_field_name("name") else {
            self.visit_children(node);
            return;
        };
        let name = self
            .file()
            .text(name_node)
            .unwrap_or("<unknown>")
            .to_owned();
        let span = self.file().span(name_node);
        match self.resolve_invocation(node, self.walk_depth) {
            Ok(Some((method, confidence))) => self.record_usage(JavaSymbolUsageOutput {
                target: method.symbol().clone(),
                kind: JavaUsageKind::Invocation,
                span: span.clone(),
                confidence,
            }),
            Ok(None) => {}
            Err(failure) => {
                self.record_member_ambiguity(&failure, JavaUsageKind::Invocation, &span);
                self.push_member_diagnostic(&failure, &name, span);
            }
        }
        for child in named_children(node) {
            if child.byte_range() != name_node.byte_range() {
                self.visit(child);
            }
        }
    }

    fn visit_method_reference(&mut self, node: Node<'_>) {
        // Arborium's Java grammar deliberately exposes method-reference parts as
        // ordered children rather than named fields: receiver, optional type
        // arguments, then an identifier (or the unnamed `new` token).
        let children = named_children(node);
        let Some(object) = children.first().copied() else {
            self.visit_children(node);
            return;
        };
        let named_method = children.iter().rev().copied().find(|child| {
            child.kind() == "identifier" && child.byte_range() != object.byte_range()
        });
        let (name, span, name_range) = if let Some(name_node) = named_method {
            let Some(name) = self.file().text(name_node).map(ToOwned::to_owned) else {
                return;
            };
            (
                name,
                self.file().span(name_node),
                Some(name_node.byte_range()),
            )
        } else {
            let Some(text) = self.file().text(node) else {
                return;
            };
            let Some(relative_start) = text.rfind("new") else {
                self.visit_children(node);
                return;
            };
            let start = node.start_byte() + relative_start;
            (
                "<init>".to_owned(),
                self.file().span_for_range(start..start + 3),
                None,
            )
        };
        let Some(owner) = self.expression_type(object, self.walk_depth) else {
            self.visit_children(node);
            return;
        };
        let candidates = self.visible_methods(&owner, &name);
        match candidates.as_slice() {
            [method] => self.record_usage(JavaSymbolUsageOutput {
                target: method.symbol().clone(),
                kind: JavaUsageKind::MethodReference,
                span: span.clone(),
                confidence: ResolutionConfidence::Resolved,
            }),
            [] if name == "<init>" && self.has_source_type(&owner) => {
                let indices = self
                    .model
                    .resolution
                    .type_lookup
                    .visible_indices(&owner, &self.file().source_set);
                self.record_type_indices(
                    &indices,
                    JavaUsageKind::MethodReference,
                    &span,
                    ResolutionConfidence::Resolved,
                );
            }
            [] if self.has_source_type(&owner) => self.push_member_diagnostic(
                &MemberResolutionFailure::Unresolved,
                &name,
                span.clone(),
            ),
            [] => {}
            _ => {
                let failure = MemberResolutionFailure::Ambiguous(
                    candidates
                        .iter()
                        .map(|method| method.symbol().clone())
                        .collect(),
                );
                self.record_member_ambiguity(&failure, JavaUsageKind::MethodReference, &span);
                self.push_member_diagnostic(&failure, &name, span);
            }
        }
        for child in children {
            if name_range
                .as_ref()
                .is_none_or(|range| child.byte_range() != *range)
            {
                self.visit(child);
            }
        }
    }

    fn visit_children(&mut self, node: Node<'_>) {
        for child in named_children(node) {
            if self.cancelled {
                break;
            }
            self.visit(child);
        }
    }

    fn resolve_type(&self, raw_type: &str) -> Result<ResolvedType, TypeResolutionFailure> {
        resolve_java_type(
            raw_type,
            self.file(),
            self.owners.last().map_or("", String::as_str),
            &self.model.resolution.type_lookup,
        )
    }

    /// Resolve a syntactically expression-shaped qualified name as a type only
    /// when Java's value namespace does not claim its left-most segment. This
    /// is the distinction needed for receivers such as
    /// `ca.teamdman.Type.staticMethod()` without turning `local.field` into a
    /// guessed type reference when a package happens to share `local`'s name.
    fn resolve_qualified_type_expression(&self, node: Node<'_>) -> Option<ResolvedType> {
        if !matches!(node.kind(), "field_access" | "scoped_identifier") {
            return None;
        }
        let raw_type = self.file().text(node)?;
        let root = raw_type.split('.').next()?.trim();
        if root.is_empty()
            || self.lookup_local(root).is_some()
            || self
                .owners
                .last()
                .is_some_and(|owner| !self.visible_fields(owner, root).is_empty())
        {
            return None;
        }
        self.resolve_type(raw_type).ok()
    }

    fn record_type_indices(
        &mut self,
        indices: &[usize],
        kind: JavaUsageKind,
        span: &JavaSourceSpanOutput,
        confidence: ResolutionConfidence,
    ) {
        for index in indices {
            self.record_usage(JavaSymbolUsageOutput {
                target: self.model.resolution.types[*index].symbol().clone(),
                kind,
                span: span.clone(),
                confidence,
            });
        }
    }

    fn record_type_ambiguity(
        &mut self,
        failure: &TypeResolutionFailure,
        kind: JavaUsageKind,
        span: &JavaSourceSpanOutput,
    ) {
        if let TypeResolutionFailure::Ambiguous { source_indices, .. } = failure {
            self.record_type_indices(
                source_indices,
                kind,
                span,
                ResolutionConfidence::PartiallyResolved,
            );
        }
    }

    fn record_member_ambiguity(
        &mut self,
        failure: &MemberResolutionFailure,
        kind: JavaUsageKind,
        span: &JavaSourceSpanOutput,
    ) {
        if let MemberResolutionFailure::Ambiguous(symbols) = failure {
            self.usages
                .extend(symbols.iter().cloned().map(|target| JavaSymbolUsageOutput {
                    target,
                    kind,
                    span: span.clone(),
                    confidence: ResolutionConfidence::PartiallyResolved,
                }));
        }
    }

    fn record_field_reference(
        &mut self,
        owner: &str,
        name: &str,
        location: Node<'_>,
        partially_resolved: bool,
    ) {
        let candidates = self.visible_fields(owner, name);
        match candidates.as_slice() {
            [field] => self.record_usage(JavaSymbolUsageOutput {
                target: field.symbol().clone(),
                kind: JavaUsageKind::FieldReference,
                span: self.file().span(location),
                confidence: if partially_resolved {
                    ResolutionConfidence::PartiallyResolved
                } else {
                    ResolutionConfidence::Resolved
                },
            }),
            [] if self.has_source_type(owner) => self.push_member_diagnostic(
                &MemberResolutionFailure::Unresolved,
                name,
                self.file().span(location),
            ),
            [] => {}
            _ => {
                let span = self.file().span(location);
                let failure = MemberResolutionFailure::Ambiguous(
                    candidates
                        .iter()
                        .map(|field| field.symbol().clone())
                        .collect(),
                );
                self.record_member_ambiguity(&failure, JavaUsageKind::FieldReference, &span);
                self.push_member_diagnostic(&failure, name, span);
            }
        }
    }

    fn visible_fields(&self, owner: &str, name: &str) -> Vec<&FieldDeclaration> {
        self.model
            .resolution
            .field_lookup
            .get(&(owner.to_owned(), name.to_owned()))
            .into_iter()
            .flatten()
            .filter_map(|index| self.model.resolution.fields.get(*index))
            .filter(|field| {
                self.model
                    .resolution
                    .type_lookup
                    .is_visible(&self.file().source_set, field.source_set())
            })
            .collect()
    }

    fn visible_methods(&self, owner: &str, name: &str) -> Vec<&MethodDeclaration> {
        self.model
            .resolution
            .method_lookup
            .get(&(owner.to_owned(), name.to_owned()))
            .into_iter()
            .flatten()
            .filter_map(|index| self.model.resolution.methods.get(*index))
            .filter(|method| {
                self.model
                    .resolution
                    .type_lookup
                    .is_visible(&self.file().source_set, method.source_set())
            })
            .collect()
    }

    fn has_source_type(&self, owner: &str) -> bool {
        !self
            .model
            .resolution
            .type_lookup
            .visible_indices(owner, &self.file().source_set)
            .is_empty()
    }

    fn is_nonreference_identifier(node: Node<'_>) -> bool {
        let Some(parent) = node.parent() else {
            return true;
        };
        if matches!(
            parent.kind(),
            "package_declaration"
                | "import_declaration"
                | "labeled_statement"
                | "break_statement"
                | "continue_statement"
        ) {
            return true;
        }
        ["name", "field"]
            .into_iter()
            .filter_map(|field| parent.child_by_field_name(field))
            .any(|candidate| candidate.byte_range() == node.byte_range())
            || matches!(
                parent.kind(),
                "type_identifier" | "scoped_type_identifier" | "scoped_identifier"
            )
    }

    fn is_receiver_identifier(node: Node<'_>) -> bool {
        let Some(parent) = node.parent() else {
            return false;
        };
        parent
            .child_by_field_name("object")
            .is_some_and(|candidate| candidate.byte_range() == node.byte_range())
            || (parent.kind() == "method_reference"
                && named_children(parent)
                    .first()
                    .is_some_and(|candidate| candidate.byte_range() == node.byte_range()))
    }

    fn lookup_local(&self, name: &str) -> Option<&LocalBinding> {
        self.scopes.iter().rev().find_map(|scope| scope.get(name))
    }

    fn push_member_diagnostic(
        &mut self,
        failure: &MemberResolutionFailure,
        member: &str,
        span: JavaSourceSpanOutput,
    ) {
        let (code, message) = match failure {
            MemberResolutionFailure::Unresolved => (
                "java.unresolved-member",
                format!("Could not resolve member `{member}` without guessing"),
            ),
            MemberResolutionFailure::Ambiguous(_) => (
                "java.ambiguous-member",
                format!("Member `{member}` resolves to more than one visible declaration"),
            ),
            MemberResolutionFailure::Inaccessible => (
                "java.inaccessible-source-set-reference",
                format!("Member `{member}` exists only in a source set that is not visible here"),
            ),
        };
        self.record_diagnostic(JavaAnalysisDiagnosticOutput {
            code: code.to_owned(),
            severity: DiagnosticSeverity::Warning,
            message,
            span: Some(span),
        });
    }

    fn resolve_invocation(
        &self,
        node: Node<'_>,
        depth: usize,
    ) -> Result<Option<(&MethodDeclaration, ResolutionConfidence)>, MemberResolutionFailure> {
        let Some(name_node) = node.child_by_field_name("name") else {
            return Ok(None);
        };
        let Some(name) = self.file().text(name_node) else {
            return Ok(None);
        };
        let owner = node.child_by_field_name("object").map_or_else(
            || self.owners.last().cloned(),
            |object| {
                if object.kind() == "this" {
                    self.owners.last().cloned()
                } else {
                    self.expression_type(object, depth + 1)
                }
            },
        );
        let mut owners = owner.into_iter().collect::<BTreeSet<_>>();
        if node.child_by_field_name("object").is_none() {
            owners.extend(
                self.file()
                    .imports
                    .static_members
                    .iter()
                    .filter(|import| import.member == name)
                    .map(|import| import.owner.clone()),
            );
            owners.extend(self.file().imports.static_wildcard_owners.iter().cloned());
        }
        if owners.is_empty() {
            return Ok(None);
        }

        let arguments = node
            .child_by_field_name("arguments")
            .map_or_default(named_children);
        let argument_types = arguments
            .iter()
            .map(|argument| self.expression_type(*argument, depth + 1))
            .collect::<Vec<_>>();
        let all_arguments_resolved = argument_types.iter().all(Option::is_some);
        let mut candidates = owners
            .iter()
            .flat_map(|owner| self.visible_methods(owner, name))
            .filter(|method| method.parameter_types.len() == argument_types.len())
            .collect::<Vec<_>>();
        if all_arguments_resolved {
            candidates.retain(|method| {
                method
                    .parameter_types
                    .iter()
                    .zip(&argument_types)
                    .all(|(parameter, argument)| {
                        argument
                            .as_deref()
                            .is_some_and(|argument| java_types_match(parameter, argument))
                    })
            });
        }
        candidates.sort_by(|left, right| left.declaration.cmp(&right.declaration));
        candidates.dedup_by(|left, right| left.declaration == right.declaration);
        match candidates.as_slice() {
            [method] => Ok(Some((
                *method,
                if all_arguments_resolved {
                    ResolutionConfidence::Resolved
                } else {
                    ResolutionConfidence::PartiallyResolved
                },
            ))),
            [] => {
                let any_source_owner = owners.iter().any(|owner| self.has_source_type(owner));
                let any_hidden_member = self.has_hidden_method(&owners, name);
                if any_hidden_member {
                    Err(MemberResolutionFailure::Inaccessible)
                } else if any_source_owner {
                    Err(MemberResolutionFailure::Unresolved)
                } else {
                    Ok(None)
                }
            }
            _ => Err(MemberResolutionFailure::Ambiguous(
                candidates
                    .iter()
                    .map(|method| method.symbol().clone())
                    .collect(),
            )),
        }
    }

    fn has_hidden_method(&self, owners: &BTreeSet<String>, name: &str) -> bool {
        owners.iter().any(|owner| {
            self.model
                .resolution
                .method_lookup
                .get(&(owner.clone(), name.to_owned()))
                .into_iter()
                .flatten()
                .filter_map(|index| self.model.resolution.methods.get(*index))
                .any(|method| {
                    !self
                        .model
                        .resolution
                        .type_lookup
                        .is_visible(&self.file().source_set, method.source_set())
                })
        })
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the Java grammar's expression variants are clearer as one exhaustive dispatcher"
    )]
    fn expression_type(&self, node: Node<'_>, depth: usize) -> Option<String> {
        if depth >= MAX_AST_WALK_DEPTH {
            return None;
        }
        match node.kind() {
            "identifier" => {
                let name = self.file().text(node)?;
                self.lookup_local(name)
                    .and_then(|binding| binding.value_type.clone())
                    .or_else(|| {
                        self.owners.last().and_then(|owner| {
                            let fields = self.visible_fields(owner, name);
                            (fields.len() == 1)
                                .then(|| fields[0].value_type.clone())
                                .flatten()
                        })
                    })
                    .or_else(|| {
                        self.resolve_type(name)
                            .ok()
                            .map(|resolved| resolved.qualified_name)
                    })
            }
            "this" => self.owners.last().cloned(),
            "scoped_identifier" => self
                .resolve_qualified_type_expression(node)
                .map(|resolved| resolved.qualified_name),
            "type_identifier" | "scoped_type_identifier" => self
                .file()
                .text(node)
                .and_then(|raw_type| self.resolve_type(raw_type).ok())
                .map(|resolved| resolved.qualified_name),
            "object_creation_expression" => node
                .child_by_field_name("type")
                .and_then(|type_node| self.file().text(type_node))
                .and_then(|raw_type| self.resolve_type(raw_type).ok())
                .map(|resolved| resolved.qualified_name),
            "array_creation_expression" => {
                let raw_type = node
                    .child_by_field_name("type")
                    .and_then(|type_node| self.file().text(type_node))?;
                let dimensions = named_children(node)
                    .into_iter()
                    .filter(|child| matches!(child.kind(), "dimensions" | "dimensions_expr"))
                    .count()
                    .max(1);
                self.resolve_type(&format!("{raw_type}{}", "[]".repeat(dimensions)))
                    .ok()
                    .map(|resolved| resolved.qualified_name)
            }
            "cast_expression" => node
                .child_by_field_name("type")
                .and_then(|type_node| self.file().text(type_node))
                .and_then(|raw_type| self.resolve_type(raw_type).ok())
                .map(|resolved| resolved.qualified_name),
            "parenthesized_expression" => first_named_child(node)
                .and_then(|expression| self.expression_type(expression, depth + 1)),
            "field_access" => {
                if let Some(resolved) = self.resolve_qualified_type_expression(node) {
                    return Some(resolved.qualified_name);
                }
                let field_name = node
                    .child_by_field_name("field")
                    .and_then(|field| self.file().text(field))?;
                let owner = node.child_by_field_name("object").and_then(|object| {
                    if object.kind() == "this" {
                        self.owners.last().cloned()
                    } else {
                        self.expression_type(object, depth + 1)
                    }
                })?;
                let fields = self.visible_fields(&owner, field_name);
                (fields.len() == 1)
                    .then(|| fields[0].value_type.clone())
                    .flatten()
            }
            "method_invocation" => self
                .resolve_invocation(node, depth)
                .ok()
                .flatten()
                .and_then(|(method, _)| method.return_type.clone()),
            "array_access" => node
                .child_by_field_name("array")
                .and_then(|array| self.expression_type(array, depth + 1))
                .and_then(|array_type| array_type.strip_suffix("[]").map(ToOwned::to_owned)),
            "decimal_integer_literal"
            | "hex_integer_literal"
            | "binary_integer_literal"
            | "octal_integer_literal" => {
                let text = self.file().text(node).unwrap_or_default();
                Some(
                    if text.ends_with('l') || text.ends_with('L') {
                        "long"
                    } else {
                        "int"
                    }
                    .to_owned(),
                )
            }
            "decimal_floating_point_literal" | "hex_floating_point_literal" => {
                let text = self.file().text(node).unwrap_or_default();
                Some(
                    if text.ends_with('f') || text.ends_with('F') {
                        "float"
                    } else {
                        "double"
                    }
                    .to_owned(),
                )
            }
            "true" | "false" => Some("boolean".to_owned()),
            "character_literal" => Some("char".to_owned()),
            "string_literal" | "text_block" => Some("java.lang.String".to_owned()),
            _ => None,
        }
    }
}

fn java_types_match(parameter: &str, argument: &str) -> bool {
    parameter == argument
        || matches!(
            (parameter, argument),
            ("long", "int") | ("float", "int" | "long") | ("double", "int" | "long" | "float")
        )
}

pub(super) fn collect_file_usages_with_limits<'a>(
    model: &'a JavaIndexModel,
    file_index: usize,
    selected_targets: Option<&'a BTreeSet<JavaSymbolIdentityOutput>>,
    usage_limit: Option<usize>,
    diagnostic_limit: Option<usize>,
    cancellation_token: Option<&'a CancellationToken>,
) -> CollectedFileUsages {
    let file = &model.files[file_index];
    let mut collector = UsageCollector {
        model,
        file_index,
        owners: Vec::new(),
        callable_scopes: Vec::new(),
        scopes: Vec::new(),
        usages: BTreeSet::new(),
        diagnostics: BTreeSet::new(),
        local_definitions: Vec::new(),
        selected_targets,
        usage_limit,
        diagnostic_limit,
        discarded_usage_candidates: 0,
        cancellation_token,
        visited_nodes: 0,
        walk_depth: 0,
        cancelled: false,
    };
    collector.collect_import_usages();
    collector.visit(file.tree.root_node());
    (
        collector.usages.into_iter().collect(),
        collector.diagnostics.into_iter().collect(),
        collector.local_definitions,
        collector.discarded_usage_candidates,
    )
}
