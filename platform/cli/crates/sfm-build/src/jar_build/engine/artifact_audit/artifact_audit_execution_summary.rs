use super::target_artifact_audit_report::TargetArtifactAuditReport;
use crate::jar_build::engine::targets::TargetFailure;

#[derive(Debug, Default)]
pub(in crate::jar_build::engine) struct ArtifactAuditExecutionSummary {
    pub(in crate::jar_build::engine) reports: Vec<TargetArtifactAuditReport>,
    pub(in crate::jar_build::engine) failures: Vec<TargetFailure>,
}
