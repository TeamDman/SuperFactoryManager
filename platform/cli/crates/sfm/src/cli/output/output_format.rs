use facet::Facet;

/// Supported renderings for typed command output.
#[derive(Facet, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum OutputFormat {
    /// Human-readable Facet pretty output.
    #[default]
    Text,
    /// Machine-readable JSON output.
    Json,
    /// Machine-readable CSV output.
    Csv,
}
