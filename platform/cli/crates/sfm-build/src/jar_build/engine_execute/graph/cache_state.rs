use super::build_paths::collect_files_under_cancellable;
use crate::jar_build::dev_stat_hash_cache::DevStatHashCache;
use crate::jar_build::engine::engine_run::ExecutionContext;
use eyre::Context as _;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::jar_build::engine) fn reset_cache_directory(
    cache_dir: &Path,
    path: &Path,
) -> eyre::Result<()> {
    // Do not simplify just one Windows path: long children retain a verbatim
    // prefix even when their short cache root can use the legacy spelling.
    let canonical_cache = canonicalize_cache_reset_path(cache_dir)?;
    let canonical_path = canonicalize_cache_reset_path(path)?;
    if !canonical_path.starts_with(&canonical_cache) {
        eyre::bail!("Refusing to reset non-cache directory {}", path.display());
    }
    if path.exists() {
        fs::remove_dir_all(path)
            .wrap_err_with(|| format!("Failed to remove {}", path.display()))?;
    }
    fs::create_dir_all(path).wrap_err_with(|| format!("Failed to create {}", path.display()))?;
    DevStatHashCache::invalidate_prefix_global(path);
    Ok(())
}

fn canonicalize_cache_reset_path(path: &Path) -> eyre::Result<PathBuf> {
    if path.exists() {
        return fs::canonicalize(path)
            .wrap_err_with(|| format!("Failed to canonicalize cache path {}", path.display()));
    }
    let parent = path
        .parent()
        .ok_or_else(|| eyre::eyre!("Cache path has no parent: {}", path.display()))?;
    let canonical_parent = canonicalize_cache_reset_path(parent)?;
    let file_name = path
        .file_name()
        .ok_or_else(|| eyre::eyre!("Cache path has no file name: {}", path.display()))?;
    Ok(canonical_parent.join(file_name))
}

pub(in crate::jar_build::engine) fn cache_state_matches(
    context: &ExecutionContext<'_>,
    state_path: &Path,
    expected_state: &str,
    required_output_dirs: &[&Path],
) -> eyre::Result<bool> {
    cache_state_matches_outputs(
        context,
        state_path,
        expected_state,
        required_output_dirs,
        &[],
    )
}

pub(in crate::jar_build::engine) fn cache_state_matches_outputs(
    context: &ExecutionContext<'_>,
    state_path: &Path,
    expected_state: &str,
    required_output_dirs: &[&Path],
    required_output_files: &[&Path],
) -> eyre::Result<bool> {
    context.bail_if_cancelled()?;
    context.plan.recheck_named_sdk()?;
    if context.plan.refresh {
        return Ok(false);
    }
    if fs::read_to_string(state_path).unwrap_or_default() != expected_state {
        return Ok(false);
    }
    for output_dir in required_output_dirs {
        context.bail_if_cancelled()?;
        if !directory_has_files(context, output_dir)? {
            return Ok(false);
        }
    }
    for output_file in required_output_files {
        context.bail_if_cancelled()?;
        if !output_file.is_file() {
            return Ok(false);
        }
    }
    Ok(true)
}

fn directory_has_files(context: &ExecutionContext<'_>, path: &Path) -> eyre::Result<bool> {
    context.bail_if_cancelled()?;
    Ok(path.is_dir() && !collect_files_under_cancellable(context, path)?.is_empty())
}

pub(in crate::jar_build::engine) fn write_cache_state(
    path: &Path,
    state: &str,
) -> eyre::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, state).wrap_err_with(|| format!("Failed to write {}", path.display()))
}
