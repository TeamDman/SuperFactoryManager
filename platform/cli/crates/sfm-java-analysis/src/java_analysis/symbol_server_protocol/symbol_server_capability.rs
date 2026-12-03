use facet::Facet;

#[derive(Facet, Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum SymbolServerCapability {
    DefinitionAtPosition,
    Cancellation,
    WorkspaceGeneration,
    Ping,
    Shutdown,
    UsageAtPosition,
    JavaInteractionMap,
}

impl SymbolServerCapability {
    #[must_use]
    pub const fn all() -> [Self; 7] {
        [
            Self::DefinitionAtPosition,
            Self::Cancellation,
            Self::WorkspaceGeneration,
            Self::Ping,
            Self::Shutdown,
            Self::UsageAtPosition,
            Self::JavaInteractionMap,
        ]
    }
}
