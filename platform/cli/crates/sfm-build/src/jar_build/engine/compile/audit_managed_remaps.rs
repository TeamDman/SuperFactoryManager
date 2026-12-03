use crate::jar_build::engine::forge_preparation_cache;
use crate::jar_build::engine::forge_preparation_cache::RemapAuditSummary;
use std::path::Path;

#[cfg(windows)]
/// # Errors
/// Returns an error if the managed remap cache or its records cannot be inspected.
pub fn audit_managed_remaps(root: &Path, key: Option<&str>) -> eyre::Result<RemapAuditSummary> {
    forge_preparation_cache::audit_managed_remaps(root, key)
}
