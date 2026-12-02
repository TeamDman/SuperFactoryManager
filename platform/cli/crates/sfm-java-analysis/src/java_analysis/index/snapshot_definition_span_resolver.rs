use crate::java_analysis::DefinitionAtPositionRequest;
use crate::java_analysis::DefinitionSourceSpanOutput;
use crate::java_analysis::JavaSourceFile;
use crate::java_analysis::JavaSourceSpanOutput;
use crate::java_analysis::JavaSourceWorkspace;
use crate::java_analysis::blake3_content_hash;
use crate::java_analysis::sha256_content_hash;
use std::collections::BTreeMap;
use std::fs;

pub(super) struct SnapshotDefinitionSpanResolver<'source> {
    files: BTreeMap<(String, String), (&'source JavaSourceFile, &'source str, bool)>,
    witnesses: BTreeMap<(String, String, String), Option<String>>,
}

impl<'source> SnapshotDefinitionSpanResolver<'source> {
    pub(super) fn new(
        workspace: &JavaSourceWorkspace,
        files: &'source [JavaSourceFile],
        sources: &'source [String],
    ) -> Self {
        let mut ordered = files
            .iter()
            .zip(sources.iter().map(String::as_str))
            .collect::<Vec<_>>();
        ordered.sort_by(|(left, _), (right, _)| {
            (&left.root_id, &left.root_relative_path, &left.absolute_path).cmp(&(
                &right.root_id,
                &right.root_relative_path,
                &right.absolute_path,
            ))
        });
        let mut by_report_identity = BTreeMap::new();
        for (file, source) in ordered {
            let editable = workspace.files.iter().any(|candidate| {
                candidate.root_id == file.root_id
                    && candidate.root_relative_path == file.root_relative_path
            });
            by_report_identity
                .entry((file.report_path.clone(), file.source_set.clone()))
                .or_insert((file, source, editable));
        }
        Self {
            files: by_report_identity,
            witnesses: BTreeMap::new(),
        }
    }

    pub(super) fn resolve(&mut self, span: &JavaSourceSpanOutput) -> DefinitionSourceSpanOutput {
        let key = (span.path.clone(), span.source_set.clone());
        if let Some((file, source, editable)) = self.files.get(&key).copied() {
            let witness_key = (
                span.path.clone(),
                span.source_set.clone(),
                span.source_hash.clone(),
            );
            let source_sha256 = self
                .witnesses
                .entry(witness_key)
                .or_insert_with(|| sha256_witness_for_blake3(&span.source_hash, source))
                .clone();
            if editable {
                return DefinitionSourceSpanOutput::from_report_span(
                    span,
                    "workspace",
                    file.root_id.clone(),
                    file.root_relative_path.clone(),
                    format!("workspace://{}/{}", file.root_id, file.root_relative_path),
                    source_sha256,
                );
            }
            return DefinitionSourceSpanOutput::from_report_span(
                span,
                "dependency-index",
                "dependency-index",
                span.path.clone(),
                format!("dependency-index://dependency-index/{}", span.path),
                source_sha256,
            );
        }
        DefinitionSourceSpanOutput::from_report_span(
            span,
            "dependency-index",
            "dependency-index",
            span.path.clone(),
            format!("dependency-index://dependency-index/{}", span.path),
            None,
        )
    }
}

fn verified_source_sha256(
    span: &JavaSourceSpanOutput,
    file: &JavaSourceFile,
    request: &DefinitionAtPositionRequest,
) -> Option<String> {
    if file.root_id == request.document.root_id
        && file.root_relative_path == request.document.root_relative_path
        && file.report_path == request.document.report_path
        && file.source_set == request.document.source_set
    {
        return sha256_witness_for_blake3(&span.source_hash, &request.document.text);
    }
    if let Some(source) = file.source_override.as_deref() {
        return sha256_witness_for_blake3(&span.source_hash, source);
    }
    let source = fs::read_to_string(&file.absolute_path).ok()?;
    sha256_witness_for_blake3(&span.source_hash, &source)
}

fn sha256_witness_for_blake3(expected_blake3: &str, source: &str) -> Option<String> {
    (blake3_content_hash(source) == expected_blake3).then(|| sha256_content_hash(source))
}

pub(crate) fn definition_at_position_span(
    span: &JavaSourceSpanOutput,
    workspace: &JavaSourceWorkspace,
    request: &DefinitionAtPositionRequest,
) -> DefinitionSourceSpanOutput {
    let mut matching_files = workspace
        .files
        .iter()
        .filter(|file| file.report_path == span.path && file.source_set == span.source_set)
        .collect::<Vec<_>>();
    matching_files.sort_by(|left, right| {
        (&left.root_id, &left.root_relative_path, &left.absolute_path).cmp(&(
            &right.root_id,
            &right.root_relative_path,
            &right.absolute_path,
        ))
    });
    if let Some(file) = matching_files.first() {
        let source_sha256 = verified_source_sha256(span, file, request);
        return DefinitionSourceSpanOutput::from_report_span(
            span,
            "workspace",
            file.root_id.clone(),
            file.root_relative_path.clone(),
            format!("workspace://{}/{}", file.root_id, file.root_relative_path),
            source_sha256,
        );
    }
    DefinitionSourceSpanOutput::from_report_span(
        span,
        "dependency-index",
        "dependency-index",
        span.path.clone(),
        format!("dependency-index://dependency-index/{}", span.path),
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::sha256_witness_for_blake3;
    use crate::java_analysis::blake3_content_hash;
    use crate::java_analysis::sha256_content_hash;

    #[test]
    fn sha256_navigation_witness_is_only_emitted_for_the_same_blake3_source() {
        let source = "package example; class Target {}\n";
        let blake3 = blake3_content_hash(source);

        assert_eq!(
            sha256_witness_for_blake3(&blake3, source),
            Some(sha256_content_hash(source))
        );
        assert_eq!(
            sha256_witness_for_blake3(&blake3, "package example; class Changed {}\n"),
            None,
            "a witness computed from different bytes would make a stale range look authoritative"
        );
    }
}
