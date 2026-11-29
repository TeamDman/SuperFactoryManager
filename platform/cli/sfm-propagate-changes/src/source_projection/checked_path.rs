use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use std::fs;
#[cfg(windows)]
use std::os::windows::fs::MetadataExt as _;
use std::path::Component;
use std::path::MAIN_SEPARATOR;
use std::path::Path;
use std::path::PathBuf;

/// Resolve an existing absolute directory without traversing reparse points.
///
/// # Errors
///
/// Rejects missing, relative, traversing or reparse-point paths.
#[cfg_attr(
    feature = "tracy",
    tracing::instrument(name = "projection.checked_directory", level = "info", skip_all)
)]
pub(crate) fn checked_directory(path: &Path) -> Result<PathBuf> {
    ensure!(
        path.is_absolute(),
        "candidate verification root must be absolute"
    );
    ensure!(
        !path
            .components()
            .any(|part| matches!(part, Component::ParentDir | Component::CurDir)),
        "candidate verification root cannot contain parent/current traversal"
    );
    for ancestor in path.ancestors() {
        let metadata = fs::symlink_metadata(ancestor)
            .wrap_err_with(|| format!("cannot inspect directory '{}'", ancestor.display()))?;
        ensure!(
            metadata.is_dir() && !is_reparse(&metadata),
            "candidate verification root traverses a reparse point or non-directory"
        );
    }
    fs::canonicalize(path).wrap_err("cannot resolve candidate verification root")
}

/// Check one locked file path and every parent below its verified root.
///
/// # Errors
///
/// Rejects unsafe, missing, nonregular or reparse-point components.
#[cfg_attr(
    feature = "tracy",
    tracing::instrument(name = "projection.checked_file", level = "info", skip_all)
)]
pub(crate) fn checked_file(root: &Path, relative: &str) -> Result<PathBuf> {
    validate_relative_path(relative)?;
    let parts = relative.split('/').collect::<Vec<_>>();
    let mut path = root.to_path_buf();
    for (index, part) in parts.iter().enumerate() {
        path.push(part);
        let metadata = fs::symlink_metadata(&path)
            .wrap_err_with(|| format!("required candidate file is missing at '{relative}'"))?;
        ensure!(
            !is_reparse(&metadata)
                && if index + 1 == parts.len() {
                    metadata.is_file()
                } else {
                    metadata.is_dir()
                },
            "candidate path is a reparse point or wrong file type at '{relative}'"
        );
    }
    Ok(path)
}

pub(crate) fn is_reparse(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        metadata.file_attributes() & 0x0000_0400 != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Compare canonical paths at directory-component boundaries.
pub(crate) fn is_within(path: &Path, parent: &Path) -> bool {
    let path = path.to_string_lossy().to_lowercase();
    let parent = parent.to_string_lossy().to_lowercase();
    path == parent || path.starts_with(&format!("{parent}{MAIN_SEPARATOR}"))
}

pub(crate) fn validate_relative_path(path: &str) -> Result<()> {
    ensure!(
        !path.is_empty()
            && !Path::new(path).is_absolute()
            && !path.contains(['\\', ':'])
            && !path.starts_with('/')
            && !path.ends_with('/'),
        "unsafe projection path '{path}'"
    );
    for segment in path.split('/') {
        ensure!(
            !segment.is_empty()
                && segment != "."
                && segment != ".."
                && !segment.ends_with([' ', '.'])
                && !segment
                    .chars()
                    .any(|ch| ch.is_control() || "<>\"|?*".contains(ch)),
            "unsafe projection path '{path}'"
        );
        let stem = segment.split('.').next().unwrap_or("").to_ascii_uppercase();
        ensure!(
            !matches!(
                stem.as_str(),
                "CON"
                    | "PRN"
                    | "AUX"
                    | "NUL"
                    | "COM1"
                    | "COM2"
                    | "COM3"
                    | "COM4"
                    | "COM5"
                    | "COM6"
                    | "COM7"
                    | "COM8"
                    | "COM9"
                    | "LPT1"
                    | "LPT2"
                    | "LPT3"
                    | "LPT4"
                    | "LPT5"
                    | "LPT6"
                    | "LPT7"
                    | "LPT8"
                    | "LPT9"
            ),
            "reserved projection path '{path}'"
        );
    }
    Ok(())
}
