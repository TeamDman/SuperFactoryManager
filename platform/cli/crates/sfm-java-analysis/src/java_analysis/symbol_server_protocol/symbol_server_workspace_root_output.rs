use facet::Facet;

/// One authoritative filesystem-to-report-root mapping resolved by the
/// worker. It is intentionally disclosed only over this local handshake,
/// never through ordinary analysis telemetry.
#[derive(Facet, Clone, Debug, Eq, PartialEq)]
pub struct SymbolServerWorkspaceRootOutput {
    pub canonical_absolute_path: String,
    pub root_id: String,
    pub source_set: String,
    pub report_root_path: String,
}
