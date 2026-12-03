use super::artifact_audit_issue::ArtifactAuditIssue;
use super::artifact_audit_issue_kind::ArtifactAuditIssueKind;
use super::artifact_audit_severity::ArtifactAuditSeverity;
use crate::jar_build::engine::ArtifactSource;
use crate::jar_build::json_path::JsonPath;
use facet::Facet;
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub(crate) struct ArtifactAuditReport {
    #[facet(proxy = JsonPath)]
    pub(crate) lockfile_path: PathBuf,
    pub(crate) passed: bool,
    pub(crate) fresh_slate_portable: bool,
    pub(crate) total_artifacts: usize,
    pub(crate) verified_artifacts: usize,
    pub(crate) error_count: usize,
    pub(crate) warning_count: usize,
    pub(crate) missing_artifacts: usize,
    pub(crate) hash_mismatches: usize,
    pub(crate) provenance_mismatches: usize,
    pub(crate) original_source_mismatches: usize,
    pub(crate) source_git_mismatches: usize,
    pub(crate) non_portable_artifacts: usize,
    pub(crate) issues: Vec<ArtifactAuditIssue>,
}

impl ArtifactAuditReport {
    pub(crate) fn new(lockfile_path: PathBuf) -> Self {
        Self {
            lockfile_path,
            passed: false,
            fresh_slate_portable: false,
            total_artifacts: 0,
            verified_artifacts: 0,
            error_count: 0,
            warning_count: 0,
            missing_artifacts: 0,
            hash_mismatches: 0,
            provenance_mismatches: 0,
            original_source_mismatches: 0,
            source_git_mismatches: 0,
            non_portable_artifacts: 0,
            issues: Vec::new(),
        }
    }
    // todo(2026-06-16) dubious helper
    pub(crate) fn push_error(
        &mut self,
        kind: ArtifactAuditIssueKind,
        coordinate: Option<String>,
        source: Option<ArtifactSource>,
        path: &Path,
        message: String,
    ) {
        self.push_issue(
            ArtifactAuditSeverity::Error,
            kind,
            coordinate,
            source,
            path,
            message,
        );
    }
    // todo(2026-06-16) dubious helper

    pub(crate) fn push_warning(
        &mut self,
        kind: ArtifactAuditIssueKind,
        coordinate: Option<String>,
        source: Option<ArtifactSource>,
        path: &Path,
        message: String,
    ) {
        self.push_issue(
            ArtifactAuditSeverity::Warning,
            kind,
            coordinate,
            source,
            path,
            message,
        );
    }
    // todo(2026-06-16) dubious helper

    fn push_issue(
        &mut self,
        severity: ArtifactAuditSeverity,
        kind: ArtifactAuditIssueKind,
        coordinate: Option<String>,
        source: Option<ArtifactSource>,
        path: &Path,
        message: String,
    ) {
        self.issues.push(ArtifactAuditIssue {
            severity,
            kind,
            coordinate,
            source,
            path: path.to_path_buf(),
            message,
        });
    }

    pub(crate) fn finalize(&mut self, require_portable_artifacts: bool) {
        self.error_count = self
            .issues
            .iter()
            .filter(|issue| issue.severity == ArtifactAuditSeverity::Error)
            .count();
        self.warning_count = self
            .issues
            .iter()
            .filter(|issue| issue.severity == ArtifactAuditSeverity::Warning)
            .count();
        self.missing_artifacts = self
            .issues
            .iter()
            .filter(|issue| {
                matches!(
                    issue.kind,
                    ArtifactAuditIssueKind::LockfileMissing
                        | ArtifactAuditIssueKind::ArtifactMissing
                        | ArtifactAuditIssueKind::DependencyArtifactMissing
                )
            })
            .count();
        self.hash_mismatches = self
            .issues
            .iter()
            .filter(|issue| {
                matches!(
                    issue.kind,
                    ArtifactAuditIssueKind::ArtifactHashMismatch
                        | ArtifactAuditIssueKind::ProvenanceHashMismatch
                )
            })
            .count();
        self.provenance_mismatches = self
            .issues
            .iter()
            .filter(|issue| issue.kind == ArtifactAuditIssueKind::ProvenanceMismatch)
            .count();
        self.original_source_mismatches = self
            .issues
            .iter()
            .filter(|issue| {
                matches!(
                    issue.kind,
                    ArtifactAuditIssueKind::OriginalSourceMissing
                        | ArtifactAuditIssueKind::OriginalSourceHashMismatch
                )
            })
            .count();
        self.source_git_mismatches = self
            .issues
            .iter()
            .filter(|issue| {
                matches!(
                    issue.kind,
                    ArtifactAuditIssueKind::SourceGitMissing
                        | ArtifactAuditIssueKind::SourceGitMismatch
                )
            })
            .count();
        self.non_portable_artifacts = self
            .issues
            .iter()
            .filter(|issue| issue.kind == ArtifactAuditIssueKind::NonPortableProvenance)
            .count();
        self.fresh_slate_portable = self.non_portable_artifacts == 0;
        self.passed =
            self.error_count == 0 && (!require_portable_artifacts || self.fresh_slate_portable);
    }
}
