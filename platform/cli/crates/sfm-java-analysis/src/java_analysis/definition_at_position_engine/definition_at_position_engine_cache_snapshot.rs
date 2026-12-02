use facet::Facet;

/// Content-free retained-state evidence suitable for logs and provider diagnostics.
#[derive(Facet, Clone, Debug, Eq, PartialEq)]
pub struct DefinitionAtPositionEngineCacheSnapshot {
    pub workspace_generation: Option<u64>,
    pub entries: u64,
    pub retained_bytes: u64,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}
