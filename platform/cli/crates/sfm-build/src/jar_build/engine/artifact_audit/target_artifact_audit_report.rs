use super::artifact_audit_report::ArtifactAuditReport;
use crate::branch_targets::BranchName;
use crate::jar_build::json_branch_name::JsonBranchName;
use crate::jar_build::json_path::JsonPath;
use facet::Facet;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub(crate) struct TargetArtifactAuditReport {
    #[facet(proxy = JsonBranchName)]
    pub(crate) branch_name: BranchName,
    #[facet(proxy = JsonPath)]
    pub(crate) worktree_path: PathBuf,
    pub(crate) report: ArtifactAuditReport,
}
