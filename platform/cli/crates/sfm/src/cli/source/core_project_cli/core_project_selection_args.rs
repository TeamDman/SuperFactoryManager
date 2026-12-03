use super::discover_source_repo_root;
use eyre::Result;
use facet::Facet;
use figue::{self as args};
use sfm_core::paths::AppHome;
use std::path::Path;
use std::path::PathBuf;

#[derive(Debug, Facet)]
pub struct CoreProjectSelectionArgs {
    /// Repository root containing projections.json and the core template tree.
    /// Defaults to the containing SFM checkout or configured `sfm repo-root`.
    #[facet(default, args::named)]
    pub repo_root: Option<PathBuf>,
    /// Exact catalog key; its values, not its spelling, select the context.
    #[facet(args::named)]
    pub projection: String,
}

impl CoreProjectSelectionArgs {
    pub(crate) fn resolve_root(&mut self, invocation_dir: &Path, app_home: &AppHome) -> Result<()> {
        if self.repo_root.is_none() {
            self.repo_root = Some(discover_source_repo_root(invocation_dir, app_home)?);
        }
        Ok(())
    }

    pub(super) fn root(&self) -> Result<&Path> {
        self.repo_root
            .as_deref()
            .ok_or_else(|| eyre::eyre!("SFM repository root was not resolved; pass --repo-root"))
    }
}
