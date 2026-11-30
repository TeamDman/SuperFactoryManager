use crate::paths::AppHome;
use eyre::Context;
use std::fs::read_to_string;
use std::path::PathBuf;

pub const REPO_ROOT_FILE: &str = "repo_root.txt";

/// Get the configured repo root path
///
/// # Errors
///
/// This function will return an error if the repo root has not been set or if the file cannot be read.
pub fn get_repo_root(app_home: &AppHome) -> eyre::Result<PathBuf> {
    require_existing_repo_root(read_repo_root(app_home)?)
}

/// Get the configured default repo root path if one has been persisted in [`AppHome`].
///
/// Returns `Ok(None)` when no default repo root has been configured yet.
///
/// # Errors
///
/// Returns an error if the config file exists but cannot be read, contains a
/// relative path, or points to a missing or non-directory path.
pub fn configured_repo_root(app_home: &AppHome) -> eyre::Result<Option<PathBuf>> {
    let repo_root_file = app_home.file_path(REPO_ROOT_FILE);
    if !repo_root_file.exists() {
        return Ok(None);
    }
    let content = read_to_string(&repo_root_file).wrap_err("Failed to read repo root file")?;
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    Ok(Some(require_existing_repo_root(PathBuf::from(trimmed))?))
}

/// Read an absolute legacy release root without ambient path resolution.
///
/// # Errors
/// Rejects relative stored settings before probing their target. The normal
/// settings commands remain available to replace the path with a canonical one.
pub fn get_legacy_release_repo_root(app_home: &AppHome) -> eyre::Result<PathBuf> {
    let root = read_repo_root(app_home)?;
    eyre::ensure!(
        root.is_absolute(),
        "legacy release commands require an absolute configured repository root; \
         reset it with `repo-root set <path>`. Catalog preparation uses \
         `source release plan --projection <key> --expected-mod-version <version>`"
    );
    require_existing_repo_root(root)
}

fn read_repo_root(app_home: &AppHome) -> eyre::Result<PathBuf> {
    let repo_root_file = app_home.file_path(REPO_ROOT_FILE);

    if !repo_root_file.exists() {
        eyre::bail!("Repo root not set. Use `sfm repo-root set <path>` to set it.");
    }

    let content = read_to_string(&repo_root_file).wrap_err("Failed to read repo root file")?;

    Ok(PathBuf::from(content.trim()))
}

fn require_existing_repo_root(path: PathBuf) -> eyre::Result<PathBuf> {
    eyre::ensure!(
        path.is_absolute(),
        "Configured repo root must be absolute. Use `sfm repo-root set <path>` to update it."
    );
    if !path.is_dir() {
        eyre::bail!(
            "Configured repo root does not exist or is not a directory: {}. Use `sfm repo-root set <path>` to update it.",
            path.display()
        );
    }

    Ok(path)
}
