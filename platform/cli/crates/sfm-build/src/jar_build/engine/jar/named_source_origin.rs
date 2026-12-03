// Explicit source-only release admission, separate from native build targets
// and from the locked platform-source-provider authority.

#[derive(Clone, Copy, Debug, facet::Facet)]
#[facet(rename_all = "snake_case")]
#[repr(u8)]
pub(crate) enum NamedSourceOrigin {
    HistoricalLocalCache,
    FreshOwnedExecution,
    ImmutableProfile,
}
