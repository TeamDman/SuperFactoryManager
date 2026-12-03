use facet::Facet;
use sfm_release_review::release_review_ledger_resolve::Resolution;

#[derive(Debug, Facet)]
pub struct ReviewSessionResolveOutput {
    pub schema: String,
    pub authority_sha256: String,
    pub resolution: Resolution,
}
