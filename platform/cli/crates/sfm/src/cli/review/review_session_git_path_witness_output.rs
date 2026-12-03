use facet::Facet;
use sfm_release_review::release_review_git;

#[derive(Debug, Facet)]
pub struct ReviewSessionGitPathWitnessOutput {
    #[facet(skip_serializing_if = Option::is_none)]
    pub utf8: Option<String>,
    pub display: String,
    pub bytes_hex: String,
}

impl From<release_review_git::AmbientGitPathWitness> for ReviewSessionGitPathWitnessOutput {
    fn from(value: release_review_git::AmbientGitPathWitness) -> Self {
        Self {
            utf8: value.utf8,
            display: value.display,
            bytes_hex: value.bytes_hex,
        }
    }
}
