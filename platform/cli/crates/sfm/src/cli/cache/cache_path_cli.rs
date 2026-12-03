use facet::Facet;
use sfm_core::paths::CacheHome;
use sfm_core::terminal_output::stdout_line;

/// Arguments for showing the cache directory path.
#[derive(Facet, Debug)]
pub struct CachePathArgs;

impl CachePathArgs {
    /// # Errors
    ///
    /// Returns an error if cache selection or writing stdout fails.
    pub fn invoke(self, cache_home: &CacheHome) -> eyre::Result<()> {
        stdout_line(cache_home.0.display())
    }
}
