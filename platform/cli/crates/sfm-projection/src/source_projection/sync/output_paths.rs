use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
#[cfg(windows)]
use std::os::windows::fs::MetadataExt as _;
use std::path::Component;
use std::path::Path;
use std::path::PathBuf;

pub(super) fn absolute_root(root: &Path) -> Result<PathBuf> {
    ensure!(
        root.is_absolute(),
        "source projection destination must be absolute"
    );
    ensure!(
        !root
            .components()
            .any(|component| component == Component::ParentDir),
        "source projection destination cannot contain '..'"
    );
    ensure!(
        root.parent().is_some() && root.file_name().is_some(),
        "source projection destination cannot be a filesystem root"
    );
    Ok(root.to_path_buf())
}

pub(in crate::source_projection) fn inspect_root(root: &Path) -> Result<()> {
    for ancestor in root.ancestors() {
        match fs::symlink_metadata(ancestor) {
            Ok(metadata) => {
                ensure!(
                    !is_reparse(&metadata),
                    "source projection destination traverses a symlink or reparse point: '{}'",
                    ancestor.display()
                );
                ensure!(
                    metadata.is_dir(),
                    "source projection destination traverses a non-directory: '{}'",
                    ancestor.display()
                );
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error).wrap_err("could not inspect projection destination"),
        }
    }
    Ok(())
}

pub(super) fn nearest_existing_parent(root: &Path) -> Result<&Path> {
    let mut current = root
        .parent()
        .ok_or_else(|| eyre::eyre!("destination has no parent"))?;
    loop {
        match fs::symlink_metadata(current) {
            Ok(metadata) if metadata.is_dir() && !is_reparse(&metadata) => {
                return Ok(current);
            }
            Ok(_) => {
                bail!("source projection staging parent is a reparse point or non-directory");
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                current = current
                    .parent()
                    .ok_or_else(|| eyre::eyre!("destination has no existing ancestor"))?;
            }
            Err(error) => return Err(error).wrap_err("could not inspect projection parent"),
        }
    }
}

pub(in crate::source_projection) fn inspect_output_parents(root: &Path, path: &str) -> Result<()> {
    let mut checked = HashSet::new();
    inspect_output_parents_cached(root, path, &mut checked)
}

pub(in crate::source_projection) fn inspect_output_parents_cached(
    root: &Path,
    path: &str,
    checked: &mut HashSet<PathBuf>,
) -> Result<()> {
    let mut parent = root
        .join(path)
        .parent()
        .ok_or_else(|| eyre::eyre!("generated output {path} has no parent"))?
        .to_path_buf();
    while parent.starts_with(root) {
        if !checked.insert(parent.clone()) {
            break;
        }
        match fs::symlink_metadata(&parent) {
            Ok(metadata) => {
                ensure!(
                    !is_reparse(&metadata) && metadata.is_dir(),
                    "generated output '{path}' traverses a symlink, reparse point or non-directory"
                );
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error).wrap_err("could not inspect generated output parent"),
        }
        if parent == root {
            break;
        }
        parent = parent
            .parent()
            .ok_or_else(|| eyre::eyre!("generated output {path} has no ancestor within its root"))?
            .to_path_buf();
    }
    Ok(())
}

pub(super) fn is_reparse(metadata: &fs::Metadata) -> bool {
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
