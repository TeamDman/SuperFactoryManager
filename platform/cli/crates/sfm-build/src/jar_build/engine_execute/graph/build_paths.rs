use crate::jar_build::engine::engine_run::ExecutionContext;
use eyre::Context as _;
use eyre::Result;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::jar_build::engine) fn collect_files_under(root: &Path) -> eyre::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    if !root.exists() {
        return Ok(files);
    }
    let mut entries = fs::read_dir(root)
        .wrap_err_with(|| format!("Failed to read {}", root.display()))?
        .collect::<Result<Vec<_>, _>>()
        .wrap_err_with(|| format!("Failed to read {}", root.display()))?;
    entries.sort_by_key(fs::DirEntry::path);
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            files.extend(collect_files_under(&path)?);
        } else if path.is_file() {
            files.push(path);
        }
    }
    Ok(files)
}

pub(in crate::jar_build::engine) fn collect_files_under_cancellable(
    context: &ExecutionContext<'_>,
    root: &Path,
) -> eyre::Result<Vec<PathBuf>> {
    context.bail_if_cancelled()?;
    let mut files = Vec::new();
    if !root.exists() {
        return Ok(files);
    }
    let mut entries = fs::read_dir(root)
        .wrap_err_with(|| format!("Failed to read {}", root.display()))?
        .collect::<Result<Vec<_>, _>>()
        .wrap_err_with(|| format!("Failed to read {}", root.display()))?;
    entries.sort_by_key(fs::DirEntry::path);
    for entry in entries {
        context.bail_if_cancelled()?;
        let path = entry.path();
        if path.is_dir() {
            files.extend(collect_files_under_cancellable(context, &path)?);
        } else if path.is_file() {
            files.push(path);
        }
    }
    Ok(files)
}

pub(in crate::jar_build::engine) fn zip_name_to_path(root: &Path, name: &str) -> PathBuf {
    name.split('/')
        .filter(|part| !part.is_empty())
        .fold(root.to_path_buf(), |path, part| path.join(part))
}
