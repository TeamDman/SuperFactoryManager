use crate::java_analysis::syntax::JavaSyntaxFile;

#[derive(Clone, Debug)]
pub(super) struct IndexSourceEvidence {
    pub(super) report_path: String,
    pub(super) source_set: String,
    pub(super) source_hash: String,
}

impl IndexSourceEvidence {
    pub(super) fn from_file(file: &JavaSyntaxFile) -> Self {
        Self {
            report_path: file.report_path.clone(),
            source_set: file.source_set.clone(),
            source_hash: file.source_hash.clone(),
        }
    }
}
