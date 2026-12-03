use super::artifact_portability_issue::ArtifactPortabilityIssue;
use facet::Facet;

#[derive(Clone, Debug, Default, Facet)]
pub(crate) struct ArtifactPortabilityAudit {
    pub(crate) fresh_slate_portable: bool,
    pub(crate) total_artifacts: usize,
    pub(crate) portable_artifacts: usize,
    pub(crate) non_portable_artifacts: usize,
    pub(crate) explicit_source_artifacts: usize,
    pub(crate) local_cache_artifacts: usize,
    pub(crate) unknown_cache_artifacts: usize,
    pub(crate) issues: Vec<ArtifactPortabilityIssue>,
}
