use super::validate_output_path::validate_output_path;
use crate::source_projection::checked_path::checked_directory;
use eyre::Result;
use eyre::ensure;
use std::path::Path;
use std::path::PathBuf;

pub const CORE_ROOT: &str = "platform/minecraft/core-liquid-template";

/// Every projected file is authored inside the canonical tree.
#[must_use]
pub fn authored_input_path(selector: &str) -> String {
    format!("{CORE_ROOT}/{selector}")
}

///
/// # Errors
/// Rejects paths outside the authored input root.
pub fn authored_input_selector(path: &str) -> Result<&str> {
    let selector = path
        .strip_prefix(CORE_ROOT)
        .and_then(|tail| tail.strip_prefix('/'))
        .ok_or_else(|| eyre::eyre!("path is outside the core template: {path}"))?;
    validate_output_path(selector)?;
    Ok(selector)
}

pub(in crate::source_projection) fn checked_core_root(root: &Path) -> Result<PathBuf> {
    ensure!(
        root.ends_with(Path::new(CORE_ROOT)),
        "core source root must use the fixed platform/minecraft/core-liquid-template layout"
    );
    checked_directory(root)
}
