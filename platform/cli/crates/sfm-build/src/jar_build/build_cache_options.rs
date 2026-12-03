use std::path::PathBuf;

/// Selects the native build cache and how to reuse its contents.
#[derive(Clone, Debug, Default)]
pub struct BuildCacheOptions {
    /// Explicit guarded native-root override.
    pub root: Option<PathBuf>,
    pub refresh: bool,
}
