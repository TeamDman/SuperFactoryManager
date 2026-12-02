use super::collect_type_declarations::qualify_name;
use super::resolved_type::ResolvedType;
use super::type_lookup::TypeLookup;
use super::type_resolution_failure::TypeResolutionFailure;
use crate::java_analysis::DiagnosticSeverity;
use crate::java_analysis::JavaAnalysisDiagnosticOutput;
use crate::java_analysis::JavaSourceSpanOutput;
use crate::java_analysis::syntax::JavaSyntaxFile;

pub(super) fn resolve_java_type(
    raw_type: &str,
    file: &JavaSyntaxFile,
    owner: &str,
    lookup: &TypeLookup,
) -> Result<ResolvedType, TypeResolutionFailure> {
    resolve_java_type_with_descriptor(raw_type, file, owner, lookup, false)
        .map(|(resolved, _)| resolved)
}

pub(super) fn resolve_java_type_with_descriptor(
    raw_type: &str,
    file: &JavaSyntaxFile,
    owner: &str,
    lookup: &TypeLookup,
    allow_void: bool,
) -> Result<(ResolvedType, String), TypeResolutionFailure> {
    let (base, dimensions) = erase_java_type(raw_type);
    let primitive_descriptor = match base.as_str() {
        "boolean" => Some("Z"),
        "byte" => Some("B"),
        "char" => Some("C"),
        "short" => Some("S"),
        "int" => Some("I"),
        "long" => Some("J"),
        "float" => Some("F"),
        "double" => Some("D"),
        "void" if allow_void && dimensions == 0 => Some("V"),
        _ => None,
    };
    if let Some(descriptor) = primitive_descriptor {
        return Ok((
            ResolvedType {
                qualified_name: format!("{base}{}", "[]".repeat(dimensions)),
                source_indices: Vec::new(),
            },
            format!("{}{descriptor}", "[".repeat(dimensions)),
        ));
    }
    if base == "void" || base == "var" || base.is_empty() || base == "<unresolved>" {
        return Err(TypeResolutionFailure::Unresolved(raw_type.to_owned()));
    }

    let mut resolved = resolve_reference_type_name(&base, file, owner, lookup)?;
    let descriptor = format!(
        "{}L{};",
        "[".repeat(dimensions),
        resolved.qualified_name.replace('.', "/")
    );
    resolved.qualified_name.push_str(&"[]".repeat(dimensions));
    Ok((resolved, descriptor))
}

fn resolve_reference_type_name(
    raw_name: &str,
    file: &JavaSyntaxFile,
    owner: &str,
    lookup: &TypeLookup,
) -> Result<ResolvedType, TypeResolutionFailure> {
    let direct_candidates = direct_import_candidates(file, raw_name);
    let imported_nested_candidates = if let Some((head, tail)) = raw_name.split_once('.') {
        direct_import_candidates(file, head)
            .into_iter()
            .map(|import| format!("{import}.{tail}"))
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let explicit_candidates = if direct_candidates.is_empty() {
        imported_nested_candidates
    } else {
        direct_candidates
    };
    if !explicit_candidates.is_empty() {
        return resolve_candidate_set(raw_name, &explicit_candidates, file, lookup);
    }

    if raw_name.contains('.') && raw_name.chars().next().is_some_and(char::is_lowercase) {
        return resolve_qualified_candidate(raw_name, file, lookup);
    }

    let mut enclosing = Some(owner);
    while let Some(current) = enclosing {
        let candidate = format!("{current}${raw_name}");
        match resolve_candidate_set(raw_name, &[candidate], file, lookup) {
            Err(TypeResolutionFailure::Unresolved(_)) => {}
            result => return result,
        }
        enclosing = current.rsplit_once('$').map(|(parent, _)| parent);
    }

    let package_candidate = qualify_name(&file.package_name, raw_name);
    match resolve_candidate_set(raw_name, &[package_candidate], file, lookup) {
        Err(TypeResolutionFailure::Unresolved(_)) => {}
        result => return result,
    }

    // `java.lang` is an implicit type-import-on-demand. It therefore shares
    // one precedence tier with explicit wildcard package imports, below
    // lexically enclosing and current-package declarations.
    let mut candidates = vec![format!("java.lang.{raw_name}")];
    for package in &file.imports.wildcard_packages {
        candidates.push(format!("{package}.{raw_name}"));
    }
    candidates.sort();
    candidates.dedup();

    resolve_candidate_set(raw_name, &candidates, file, lookup)
}

pub(super) fn resolve_qualified_candidate(
    candidate: &str,
    file: &JavaSyntaxFile,
    lookup: &TypeLookup,
) -> Result<ResolvedType, TypeResolutionFailure> {
    resolve_candidate_set(candidate, &[candidate.to_owned()], file, lookup)
}

fn resolve_candidate_set(
    display_name: &str,
    candidates: &[String],
    file: &JavaSyntaxFile,
    lookup: &TypeLookup,
) -> Result<ResolvedType, TypeResolutionFailure> {
    let mut visible = Vec::new();
    let mut inaccessible = false;
    for candidate in candidates {
        let all = lookup.all_indices(candidate);
        let available = lookup.visible_indices(candidate, &file.source_set);
        inaccessible |= !all.is_empty() && available.is_empty();
        visible.extend(available);
    }
    visible.sort_unstable();
    visible.dedup();
    match visible.as_slice() {
        [index] => Ok(ResolvedType {
            qualified_name: lookup.types[*index].qualified_name.clone(),
            source_indices: visible,
        }),
        [] if inaccessible => Err(TypeResolutionFailure::Inaccessible(display_name.to_owned())),
        [] => Err(TypeResolutionFailure::Unresolved(display_name.to_owned())),
        _ => Err(TypeResolutionFailure::Ambiguous {
            name: display_name.to_owned(),
            source_indices: visible,
        }),
    }
}

fn direct_import_candidates(file: &JavaSyntaxFile, simple_name: &str) -> Vec<String> {
    let mut qualified_names =
        file.imports
            .direct_types
            .get(simple_name)
            .map_or_else(Vec::new, |imports| {
                imports
                    .iter()
                    .map(|import| import.qualified_name.clone())
                    .collect::<Vec<_>>()
            });
    qualified_names.sort();
    qualified_names.dedup();
    qualified_names
}

fn erase_java_type(raw_type: &str) -> (String, usize) {
    let mut value = raw_type.trim().replace("...", "[]");
    while value.starts_with('@') {
        let split = value.find(char::is_whitespace).unwrap_or(value.len());
        value = value[split..].trim_start().to_owned();
    }
    if let Some(bound) = value.strip_prefix("? extends ") {
        value = bound.to_owned();
    } else if value.starts_with('?') {
        "java.lang.Object".clone_into(&mut value);
    }
    let mut erased = String::new();
    let mut generic_depth = 0usize;
    for character in value.chars() {
        match character {
            '<' => generic_depth += 1,
            '>' => generic_depth = generic_depth.saturating_sub(1),
            _ if generic_depth == 0 => erased.push(character),
            _ => {}
        }
    }
    let mut dimensions = 0;
    let mut base = erased.trim().to_owned();
    while let Some(component) = base.strip_suffix("[]") {
        dimensions += 1;
        base = component.trim().to_owned();
    }
    (base, dimensions)
}

pub(super) fn type_resolution_diagnostic(
    failure: TypeResolutionFailure,
    span: JavaSourceSpanOutput,
    role: &str,
) -> JavaAnalysisDiagnosticOutput {
    let (code, message) = match failure {
        TypeResolutionFailure::Unresolved(name) => (
            "java.unresolved-type",
            format!("Could not resolve {role} `{name}` without guessing"),
        ),
        TypeResolutionFailure::Ambiguous { name, .. } => (
            "java.ambiguous-type",
            format!("{role} `{name}` resolves to more than one visible source declaration"),
        ),
        TypeResolutionFailure::Inaccessible(name) => (
            "java.inaccessible-source-set-reference",
            format!("{role} `{name}` exists only in a source set that is not visible here"),
        ),
    };
    JavaAnalysisDiagnosticOutput {
        code: code.to_owned(),
        severity: DiagnosticSeverity::Warning,
        message,
        span: Some(span),
    }
}
