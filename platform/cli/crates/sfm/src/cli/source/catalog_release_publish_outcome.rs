use facet::Facet;

/// High-level execution outcome of `sfm source release publish`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Facet)]
#[repr(u8)]
#[facet(rename_all = "snake_case")]
pub enum CatalogReleasePublishOutcome {
    /// Preflight verification succeeded; no tags, files, or provider objects were mutated.
    DryRun,
    /// Operator declined confirmation before any tag or upload mutation occurred.
    Aborted,
    /// Tag and selected provider uploads completed.
    Published,
}
