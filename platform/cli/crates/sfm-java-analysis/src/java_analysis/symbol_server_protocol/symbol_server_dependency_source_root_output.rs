use facet::Facet;

/// One already-acquired dependency source root available for exact addressed
/// navigation. Concrete paths are disclosed only in the local worker hello.
#[derive(Facet, Clone, Debug, Eq, PartialEq)]
pub struct SymbolServerDependencySourceRootOutput {
    pub canonical_absolute_path: String,
    pub root_id: String,
    pub source_set: String,
    pub report_prefix: String,
}
