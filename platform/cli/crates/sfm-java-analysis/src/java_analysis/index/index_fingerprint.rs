use super::index_source_evidence::IndexSourceEvidence;
use crate::java_analysis::JavaAnalysisDiagnosticOutput;
use crate::java_analysis::JavaSourceSpanOutput;
use crate::java_analysis::JavaSymbolDefinitionOutput;
use crate::java_analysis::JavaSymbolIdentityOutput;
use crate::java_analysis::JavaSymbolUsageOutput;
use blake3::Hasher;

pub(super) fn index_fingerprint(
    evidence: &[IndexSourceEvidence],
    definitions: &[JavaSymbolDefinitionOutput],
    usages: &[JavaSymbolUsageOutput],
    diagnostics: &[JavaAnalysisDiagnosticOutput],
) -> String {
    let mut hasher = Hasher::new();
    hasher.update(b"sfm-java-symbol-index/1\0");
    for file in evidence {
        hash_string(&mut hasher, &file.report_path);
        hash_string(&mut hasher, &file.source_set);
        hash_string(&mut hasher, &file.source_hash);
    }
    for definition in definitions {
        hash_identity(&mut hasher, &definition.symbol);
        hash_span(&mut hasher, &definition.identifier_span);
        hash_span(&mut hasher, &definition.declaration_span);
        hash_string(&mut hasher, &format!("{:?}", definition.confidence));
    }
    for usage in usages {
        hash_identity(&mut hasher, &usage.target);
        hash_string(&mut hasher, &format!("{:?}", usage.kind));
        hash_span(&mut hasher, &usage.span);
        hash_string(&mut hasher, &format!("{:?}", usage.confidence));
    }
    for diagnostic in diagnostics {
        hash_string(&mut hasher, &diagnostic.code);
        hash_string(&mut hasher, &format!("{:?}", diagnostic.severity));
        hash_string(&mut hasher, &diagnostic.message);
        if let Some(span) = &diagnostic.span {
            hash_span(&mut hasher, span);
        }
    }
    format!("blake3:{}", hasher.finalize().to_hex())
}

fn hash_identity(hasher: &mut Hasher, identity: &JavaSymbolIdentityOutput) {
    hash_string(hasher, &format!("{:?}", identity.kind));
    hash_string(hasher, &identity.owner);
    hash_string(hasher, &identity.name);
    hash_string(hasher, identity.descriptor.as_deref().unwrap_or_default());
    hash_string(hasher, &identity.qualified_name);
}

fn hash_span(hasher: &mut Hasher, span: &JavaSourceSpanOutput) {
    hash_string(hasher, &span.path);
    hash_string(hasher, &span.source_set);
    hash_string(hasher, &span.source_hash);
    hasher.update(&span.start_byte.to_le_bytes());
    hasher.update(&span.end_byte.to_le_bytes());
    hasher.update(&span.start_line.to_le_bytes());
    hasher.update(&span.start_column.to_le_bytes());
    hasher.update(&span.end_line.to_le_bytes());
    hasher.update(&span.end_column.to_le_bytes());
}

fn hash_string(hasher: &mut Hasher, value: &str) {
    hasher.update(&(value.len() as u64).to_le_bytes());
    hasher.update(value.as_bytes());
}
