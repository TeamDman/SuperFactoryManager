use crate::jar_build::engine::ArtifactAuditIssueKind;
use crate::jar_build::engine::ArtifactAuditSeverity;
use crate::jar_build::engine::ArtifactSource;
use crate::jar_build::json_path::JsonPath;
use facet::Facet;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub(crate) struct ArtifactAuditIssue {
    pub(crate) severity: ArtifactAuditSeverity,
    pub(crate) kind: ArtifactAuditIssueKind,
    pub(crate) coordinate: Option<String>,
    pub(crate) source: Option<ArtifactSource>,
    #[facet(proxy = JsonPath)]
    pub(crate) path: PathBuf,
    pub(crate) message: String,
}
