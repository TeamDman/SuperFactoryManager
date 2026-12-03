use facet::Facet;

#[derive(Debug, Facet)]
pub struct ReviewSessionRefreshDiagnosticOutput {
    pub code: String,
    pub message: String,
}
