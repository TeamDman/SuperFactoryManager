use crate::source_projection::checked_path::is_reparse;
use eyre::Result;
use eyre::WrapErr as _;
use eyre::ensure;
use std::fs;
use std::io;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;

/// Create/check only normal directory descendants; never traverse a link or reparse point.
pub(crate) fn ensure_owned_directory(owner: &Path, path: &Path) -> Result<()> {
    let owner = canonical_directory(owner)?;
    let relative = checked_descendant(&owner, path)?;
    let mut current = owner;
    for part in relative.components() {
        current.push(part);
        match fs::symlink_metadata(&current) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                match fs::create_dir(&current) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error.into()),
                }
            }
            result => {
                result?;
            }
        }
        let metadata = fs::symlink_metadata(&current)?;
        ensure!(
            metadata.is_dir() && !is_reparse(&metadata),
            "owned directory is a link or non-directory"
        );
    }
    ensure!(
        same_path_spelling(&canonical_directory(path)?, path),
        "owned directory spelling is not canonical: {}",
        path.display()
    );
    Ok(())
}

pub(super) fn safe_label(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
}

pub(super) fn safe_relative(relative: &str) -> Result<()> {
    ensure!(
        !relative.is_empty() && relative.len() <= 4096 && relative.split('/').count() <= 128,
        "snapshot relative path exceeds limit or is empty"
    );
    for name in relative.split('/') {
        ensure!(
            !name.is_empty()
                && name != "."
                && name != ".."
                && name.len() <= 255
                && !name.ends_with(['.', ' '])
                && !name
                    .chars()
                    .any(|character| character.is_control() || "\\:<>\"|?*".contains(character)),
            "unsafe snapshot relative path"
        );
        let device = name
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end_matches(' ')
            .to_ascii_uppercase();
        let numbered_device = device
            .strip_prefix("COM")
            .or_else(|| device.strip_prefix("LPT"));
        ensure!(
            !matches!(
                device.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
            ) && !numbered_device.is_some_and(|number| matches!(
                number,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )),
            "snapshot path contains a reserved Windows device name"
        );
    }
    Ok(())
}

pub(super) fn relative_string(owner: &Path, path: &Path) -> Result<String> {
    let relative = checked_descendant(owner, path)?;
    let relative = portable_relative(&relative)?;
    safe_relative(&relative)?;
    Ok(relative)
}

pub(crate) fn checked_descendant(owner: &Path, path: &Path) -> Result<PathBuf> {
    ensure!(path.is_absolute(), "snapshot path must be absolute");
    ensure!(
        !path
            .components()
            .any(|part| matches!(part, Component::ParentDir | Component::CurDir)),
        "snapshot path traverses a dot component"
    );
    let relative = relative_spelling(owner, path)
        .ok_or_else(|| eyre::eyre!("snapshot path is outside its owner"))?;
    if !relative.as_os_str().is_empty() {
        safe_relative(&portable_relative(&relative)?)?;
    }
    Ok(relative)
}

// Windows canonicalization retains a verbatim prefix only for long paths.
// Compare that prefix representation without changing case or any path component.
pub(crate) fn same_path_spelling(left: &Path, right: &Path) -> bool {
    relative_spelling(left, right).is_some_and(|relative| relative.as_os_str().is_empty())
}

pub(crate) fn relative_spelling(owner: &Path, path: &Path) -> Option<PathBuf> {
    let mut owner_parts = owner.components();
    let mut path_parts = path.components();
    if !same_initial_component(owner_parts.next(), path_parts.next()) {
        return None;
    }
    for owner_part in owner_parts {
        if Some(owner_part) != path_parts.next() {
            return None;
        }
    }
    Some(path_parts.as_path().to_owned())
}

fn same_initial_component(left: Option<Component<'_>>, right: Option<Component<'_>>) -> bool {
    if left == right {
        return true;
    }
    #[cfg(windows)]
    {
        use std::path::Prefix;
        if let (Some(Component::Prefix(left)), Some(Component::Prefix(right))) = (left, right) {
            return match (left.kind(), right.kind()) {
                (Prefix::Disk(left), Prefix::VerbatimDisk(right))
                | (Prefix::VerbatimDisk(left), Prefix::Disk(right)) => left == right,
                (
                    Prefix::UNC(left_server, left_share),
                    Prefix::VerbatimUNC(right_server, right_share),
                )
                | (
                    Prefix::VerbatimUNC(left_server, left_share),
                    Prefix::UNC(right_server, right_share),
                ) => left_server == right_server && left_share == right_share,
                _ => false,
            };
        }
    }
    false
}

pub(super) fn portable_relative(path: &Path) -> Result<String> {
    let mut names = Vec::new();
    for component in path.components() {
        let Component::Normal(name) = component else {
            eyre::bail!("unsafe snapshot path component");
        };
        names.push(
            name.to_str()
                .ok_or_else(|| eyre::eyre!("snapshot path is not UTF-8"))?,
        );
    }
    Ok(names.join("/"))
}

pub(super) fn canonical_directory(path: &Path) -> Result<PathBuf> {
    ensure!(path.is_absolute(), "snapshot directory must be absolute");
    ensure!(
        !path
            .components()
            .any(|part| matches!(part, Component::ParentDir | Component::CurDir)),
        "snapshot directory traverses a dot component"
    );
    for ancestor in path.ancestors() {
        let metadata = fs::symlink_metadata(ancestor).wrap_err_with(|| {
            format!("cannot inspect snapshot directory {}", ancestor.display())
        })?;
        ensure!(
            metadata.is_dir() && !is_reparse(&metadata),
            "snapshot ancestry contains a link, reparse point or non-directory"
        );
    }
    Ok(dunce::canonicalize(path)?)
}

pub(super) fn checked_file(path: &Path) -> Result<PathBuf> {
    ensure!(path.is_absolute(), "snapshot file must be absolute");
    let parent = path
        .parent()
        .ok_or_else(|| eyre::eyre!("snapshot file has no parent"))?;
    let parent = canonical_directory(parent)?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| eyre::eyre!("snapshot file name is not UTF-8"))?;
    safe_relative(name)?;
    let canonical = parent.join(name);
    let metadata = fs::symlink_metadata(&canonical)?;
    ensure!(
        metadata.is_file() && !is_reparse(&metadata),
        "snapshot file is a link or nonregular file"
    );
    Ok(canonical)
}
