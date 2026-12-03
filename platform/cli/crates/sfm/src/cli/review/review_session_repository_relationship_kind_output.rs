use facet::Facet;
use sfm_release_review::release_review_git;

#[derive(Clone, Copy, Debug, Facet)]
#[facet(rename_all = "snake_case")]
#[repr(u8)]
pub enum ReviewSessionRepositoryRelationshipKindOutput {
    Exact,
    ReviewEvidenceOnly,
    SourceAffectingDivergence,
}

impl From<release_review_git::AmbientRepositoryRelationshipKind>
    for ReviewSessionRepositoryRelationshipKindOutput
{
    fn from(value: release_review_git::AmbientRepositoryRelationshipKind) -> Self {
        match value {
            release_review_git::AmbientRepositoryRelationshipKind::Exact => Self::Exact,
            release_review_git::AmbientRepositoryRelationshipKind::ReviewEvidenceOnly => {
                Self::ReviewEvidenceOnly
            }
            release_review_git::AmbientRepositoryRelationshipKind::SourceAffectingDivergence => {
                Self::SourceAffectingDivergence
            }
        }
    }
}
