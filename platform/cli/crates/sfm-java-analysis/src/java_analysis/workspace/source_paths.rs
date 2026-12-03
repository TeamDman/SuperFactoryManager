use eyre::Context as _;
use std::path::Path;
use std::path::PathBuf;

/// Resolve an absolute, symlink-normalized path even when the final generated
/// source directory does not exist yet. The nearest existing ancestor is
/// canonicalized before the missing suffix is appended.
pub(super) fn canonical_absolute_path(path: &Path) -> eyre::Result<PathBuf> {
    let mut existing = path;
    let mut missing = Vec::new();
    while !existing.exists() {
        let name = existing.file_name().ok_or_else(|| {
            eyre::eyre!("Could not find an existing ancestor for {}", path.display())
        })?;
        missing.push(name.to_os_string());
        existing = existing.parent().ok_or_else(|| {
            eyre::eyre!("Could not find an existing ancestor for {}", path.display())
        })?;
    }
    let mut canonical = dunce::canonicalize(existing).wrap_err_with(|| {
        format!(
            "Failed to canonicalize source root ancestor {}",
            existing.display()
        )
    })?;
    for component in missing.into_iter().rev() {
        canonical.push(component);
    }
    Ok(canonical)
}

pub(super) fn worktree_relative(worktree: &Path, path: &Path) -> String {
    path.strip_prefix(worktree).map_or_else(
        |_| normalize_slashes(&path.to_string_lossy()),
        |relative| normalize_slashes(&relative.to_string_lossy()),
    )
}

pub(super) fn path_relative(root: &Path, path: &Path) -> eyre::Result<String> {
    let relative = path
        .strip_prefix(root)
        .wrap_err_with(|| format!("{} is not beneath {}", path.display(), root.display()))?;
    Ok(normalize_slashes(&relative.to_string_lossy()))
}

pub(super) fn normalize_slashes(value: &str) -> String {
    value.replace('\\', "/")
}

pub(super) fn normalize_requested_source_path(value: &str) -> eyre::Result<String> {
    let value = normalize_slashes(value.trim());
    if value.is_empty() {
        eyre::bail!("Java source path cannot be empty");
    }
    if value.starts_with('/')
        || value
            .split('/')
            .any(|segment| segment.is_empty() || matches!(segment, "." | ".."))
    {
        eyre::bail!("Java source path `{value}` is not a normalized relative path");
    }
    Ok(value)
}
