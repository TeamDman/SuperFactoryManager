pub const DEFAULT_DEFINITION_ENGINE_MAX_FACT_ENTRIES: usize = 4_096;

pub const DEFAULT_DEFINITION_ENGINE_MAX_FACT_BYTES: usize = 256 * 1024 * 1024;

pub(super) const DEFAULT_DEFINITION_ENGINE_MAX_RESOLUTION_SURFACES: usize = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DefinitionAtPositionEngineLimits {
    pub max_fact_entries: usize,
    pub max_fact_bytes: usize,
}

impl Default for DefinitionAtPositionEngineLimits {
    fn default() -> Self {
        Self {
            max_fact_entries: DEFAULT_DEFINITION_ENGINE_MAX_FACT_ENTRIES,
            max_fact_bytes: DEFAULT_DEFINITION_ENGINE_MAX_FACT_BYTES,
        }
    }
}
