use crate::java_analysis::DefinitionDependencySourceRoot;
use crate::java_analysis::DefinitionSourceSpanOutput;
use crate::java_analysis::JavaSourceSpanOutput;
use crate::java_analysis::blake3_content_hash;
use crate::java_analysis::contributed_address;
use crate::java_analysis::sha256_content_hash;
use std::fs;

pub(super) fn enrich_dependency_source_span(
    span: &mut DefinitionSourceSpanOutput,
    roots: &[DefinitionDependencySourceRoot],
) {
    if span.resolver_id != "dependency-index" {
        return;
    }
    let mut matches = Vec::new();
    for root in roots {
        if root.source_set != span.source_set {
            continue;
        }
        let prefix = root.report_prefix.trim_end_matches('/');
        let Some(relative) = span
            .report_path
            .strip_prefix(prefix)
            .and_then(|tail| tail.strip_prefix('/'))
        else {
            continue;
        };
        if relative.is_empty() || relative.split('/').any(str::is_empty) {
            continue;
        }
        let mut native = root.canonical_absolute_path.clone();
        for segment in relative.split('/') {
            native.push(segment);
        }
        let Ok(source) = fs::read_to_string(native) else {
            continue;
        };
        if blake3_content_hash(&source) != span.source_hash {
            continue;
        }
        matches.push((root, relative.to_owned(), source));
    }
    let [(root, relative, source)] = matches.as_slice() else {
        return;
    };
    "dependency-source".clone_into(&mut span.resolver_id);
    span.root_id.clone_from(&root.root_id);
    span.root_relative_path.clone_from(relative);
    span.address = contributed_address("dependency-source", &root.root_id, relative);
    span.source_sha256 = Some(sha256_content_hash(source));
}

pub(super) fn source_span_witness(span: &JavaSourceSpanOutput) -> String {
    format!(
        "{}:{}:{}..{}:{}",
        span.path, span.start_line, span.start_column, span.end_line, span.end_column
    )
}
