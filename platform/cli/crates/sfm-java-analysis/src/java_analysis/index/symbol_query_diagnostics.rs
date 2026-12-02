use crate::java_analysis::DiagnosticSeverity;
use crate::java_analysis::JavaAnalysisDiagnosticOutput;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use crate::java_analysis::JavaSymbolGlob;
use crate::java_analysis::JavaSymbolSelector;
use crate::java_analysis::JavaSymbolUsageOutput;
use std::collections::BTreeSet;

pub(super) fn relevant_diagnostics(
    selector: &JavaSymbolSelector,
    _definitions: &[JavaSymbolDefinitionOutput],
    _usages: &[JavaSymbolUsageOutput],
    diagnostics: &[JavaAnalysisDiagnosticOutput],
) -> Vec<JavaAnalysisDiagnosticOutput> {
    let (owner, member) = match selector {
        JavaSymbolSelector::Type { owner } => (owner.as_str(), None),
        JavaSymbolSelector::Field { owner, name }
        | JavaSymbolSelector::Method { owner, name, .. } => (owner.as_str(), Some(name.as_str())),
    };
    let simple_owner = owner.rsplit(['.', '$']).next().unwrap_or(owner);
    let owner_marker = format!("`{owner}`");
    let simple_owner_marker = format!("`{simple_owner}`");
    let member_marker = member.map(|member| format!("`{member}`"));
    let mut selected = diagnostics
        .iter()
        .filter(|diagnostic| {
            (diagnostic.code == "java.parse-gap" && diagnostic.span.is_some())
                || diagnostic.message.contains(&owner_marker)
                || diagnostic.message.contains(&simple_owner_marker)
                || member_marker
                    .as_ref()
                    .is_some_and(|member| diagnostic.message.contains(member))
        })
        .cloned()
        .collect::<Vec<_>>();
    selected.sort();
    selected.dedup();
    if diagnostics.len() > selected.len() {
        selected.push(JavaAnalysisDiagnosticOutput {
            code: "java.unrelated-workspace-diagnostics-suppressed".to_owned(),
            severity: DiagnosticSeverity::Info,
            message: format!(
                "Additional diagnostics unrelated to selector `{}` were suppressed",
                selector.canonical()
            ),
            span: None,
        });
    }
    selected
}

pub(super) fn relevant_list_diagnostics(
    pattern: &JavaSymbolGlob,
    definitions: &[JavaSymbolDefinitionOutput],
    diagnostics: &[JavaAnalysisDiagnosticOutput],
) -> Vec<JavaAnalysisDiagnosticOutput> {
    let selected_paths = definitions
        .iter()
        .flat_map(|definition| {
            [
                definition.identifier_span.path.as_str(),
                definition.declaration_span.path.as_str(),
            ]
        })
        .collect::<BTreeSet<_>>();
    let mut selected = diagnostics
        .iter()
        .filter(|diagnostic| {
            diagnostic
                .span
                .as_ref()
                .is_some_and(|span| selected_paths.contains(span.path.as_str()))
        })
        .cloned()
        .collect::<Vec<_>>();
    selected.sort();
    selected.dedup();
    let suppressed = diagnostics.len().saturating_sub(selected.len());
    if suppressed > 0 {
        selected.push(JavaAnalysisDiagnosticOutput {
            code: "java.unrelated-list-diagnostics-suppressed".to_owned(),
            severity: DiagnosticSeverity::Info,
            message: format!(
                "Suppressed {suppressed} diagnostics outside files matched by symbol glob `{}`",
                pattern.pattern()
            ),
            span: None,
        });
    }
    selected
}
