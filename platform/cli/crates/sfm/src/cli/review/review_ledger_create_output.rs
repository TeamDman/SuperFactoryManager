use facet::Facet;

#[derive(Debug, Facet)]
pub struct ReviewLedgerCreateOutput {
    pub schema: String,
    pub file: String,
    pub review_id: String,
    pub byte_count: usize,
    pub after_kind: String,
}
