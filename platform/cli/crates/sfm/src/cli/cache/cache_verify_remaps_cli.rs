//! Explicit expensive audit of every managed dependency remap entry.

use super::cache_report_cli::checked_existing_root;
use eyre::ensure;
use facet::Facet;
use figue as args;
#[cfg(windows)]
use sfm_build::jar_build::engine::audit_managed_remaps;
use sfm_build::jar_build::engine::resolve_native_cache_path;
use sfm_core::paths::CacheHome;
use sfm_core::terminal_output::stdout_line;
use sfm_projection::sfm_repo_path::SfmRepoPath;
use std::path::PathBuf;

#[derive(Facet, Debug)]
pub struct CacheVerifyRemapsArgs {
    /// Existing catalogued projection in the checkout that owns the cache.
    #[facet(args::named)]
    pub project_root: PathBuf,
    /// Existing managed cache root that defaults to the configured SFM cache root.
    #[facet(default, args::named)]
    pub cache_root: Option<PathBuf>,
    /// Audit only this named recipe directory or legacy digest; by default audit every key.
    #[facet(default, args::named)]
    pub key: Option<String>,
}

impl CacheVerifyRemapsArgs {
    /// Rehash complete outputs. Never publish a seal, repair or delete.
    /// # Errors
    /// Returns an error if the selected remap inventory cannot be read or verified.
    pub fn invoke(self, cache_home: Option<&CacheHome>) -> eyre::Result<()> {
        let (repo_root, _) = SfmRepoPath::for_projection(&self.project_root)?;
        let logical = resolve_native_cache_path(&repo_root, self.cache_root.as_deref(), cache_home);
        let physical = checked_existing_root(&logical)?;
        let root = physical.join("dependency-remap-v1");
        #[cfg(windows)]
        {
            let summary = audit_managed_remaps(&root, self.key.as_deref())?;
            stdout_line(format!(
                "Remap audit: {} keys, {} verified, {} incomplete, {} damaged, {} scratch roots excluded",
                summary.keys,
                summary.verified,
                summary.incomplete.len(),
                summary.damaged.len(),
                summary.scratch_roots
            ))?;
            for path in &summary.incomplete {
                stdout_line(format!("  incomplete: {}", path.display()))?;
            }
            for (path, reason) in &summary.damaged {
                stdout_line(format!("  damaged: {}: {reason}", path.display()))?;
            }
            ensure!(
                summary.incomplete.is_empty() && summary.damaged.is_empty(),
                "Remap audit found incomplete or damaged entries"
            );
            Ok(())
        }
        #[cfg(not(windows))]
        {
            let _ = (root, self.key);
            eyre::bail!("Managed dependency remaps are currently supported on Windows")
        }
    }
}
