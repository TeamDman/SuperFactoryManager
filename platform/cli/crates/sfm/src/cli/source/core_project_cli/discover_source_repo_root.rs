use eyre::Result;
use sfm_core::paths::AppHome;
use sfm_projection::core_catalog::CoreCatalog;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::cli::source) fn discover_source_repo_root(
    invocation_dir: &Path,
    app_home: &AppHome,
) -> Result<PathBuf> {
    let loaded = CoreCatalog::load_for_invocation_with_app_home(None, invocation_dir, app_home)?;
    Ok(loaded.repo_root.into())
}
