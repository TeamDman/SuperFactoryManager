use facet::Facet;
use sfm_release_review::release_review_git;

#[derive(Debug, Facet)]
pub struct ReviewSessionRepositoryDiagnosticOutput {
    pub code: String,
    pub message: String,
}

impl From<release_review_git::AmbientRepositoryDiagnostic>
    for ReviewSessionRepositoryDiagnosticOutput
{
    fn from(value: release_review_git::AmbientRepositoryDiagnostic) -> Self {
        Self {
            code: value.code,
            message: value.message,
        }
    }
}
