use super::super::JavaAnalysisContextOutput;
use super::super::JavaClasspathMode;
use super::super::JavaSourceExclusionOutput;
use super::super::JavaSourceRootOutput;
use super::super::JavaSourceSetOutput;
use super::java_source_file::JavaSourceFile;

pub const JAVA_PARSER_FINGERPRINT: &str = "arborium-java/2.18.1";

#[expect(
    clippy::too_many_arguments,
    reason = "the versioned report context is assembled at one deterministic boundary"
)]
pub(super) fn context(
    branch: &str,
    minecraft_version: &str,
    java_release: &str,
    mut roots: Vec<JavaSourceRootOutput>,
    mut source_sets: Vec<JavaSourceSetOutput>,
    mut exclusions: Vec<JavaSourceExclusionOutput>,
    classpath_mode: JavaClasspathMode,
    classpath_fingerprint: String,
    files: &[JavaSourceFile],
) -> JavaAnalysisContextOutput {
    roots.sort_by(|left, right| left.id.cmp(&right.id));
    source_sets.sort_by(|left, right| left.id.cmp(&right.id));
    for source_set in &mut source_sets {
        source_set.visible_source_sets.sort();
        source_set.visible_source_sets.dedup();
    }
    exclusions.sort();
    let workspace_fingerprint = fingerprint(
        files
            .iter()
            .map(|file| format!("{}:{}", file.source_set, file.report_path)),
    );
    JavaAnalysisContextOutput {
        branch: branch.to_owned(),
        minecraft_version: minecraft_version.to_owned(),
        java_release: java_release.to_owned(),
        jdk: format!("java-{java_release}"),
        source_roots: roots,
        source_sets,
        source_exclusions: exclusions,
        classpath_mode,
        classpath_fingerprint,
        parser_fingerprint: JAVA_PARSER_FINGERPRINT.to_owned(),
        index_fingerprint: workspace_fingerprint,
    }
}

pub(super) fn fingerprint(values: impl IntoIterator<Item = impl AsRef<str>>) -> String {
    let mut hasher = blake3::Hasher::new();
    for value in values {
        let value = value.as_ref().as_bytes();
        hasher.update(&(value.len() as u64).to_le_bytes());
        hasher.update(value);
    }
    format!("blake3:{}", hasher.finalize().to_hex())
}
