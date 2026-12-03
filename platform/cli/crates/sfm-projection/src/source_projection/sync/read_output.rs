use super::output_paths::is_reparse;
use crate::source_projection::provenance::MAX_MANIFEST_BYTES;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use std::fs;
use std::io::ErrorKind;
use std::io::Read as _;
use std::path::Path;

pub(in crate::source_projection) fn read_regular_file_if_present(
    path: &Path,
) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            ensure!(
                metadata.is_file() && !is_reparse(&metadata),
                "source projection path is not a regular non-reparse file: '{}'",
                path.display()
            );
            Ok(Some(fs::read(path).wrap_err_with(|| {
                format!("could not read '{}'", path.display())
            })?))
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => {
            Err(error).wrap_err_with(|| format!("could not inspect '{}'", path.display()))
        }
    }
}

pub(super) fn read_manifest_if_present(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            ensure!(
                metadata.is_file() && !is_reparse(&metadata),
                "source projection manifest is not a regular non-reparse file"
            );
            ensure!(
                metadata.len() <= MAX_MANIFEST_BYTES as u64,
                "source projection manifest exceeds the {MAX_MANIFEST_BYTES}-byte limit"
            );
            let mut bytes = Vec::new();
            fs::File::open(path)?
                .take(MAX_MANIFEST_BYTES as u64 + 1)
                .read_to_end(&mut bytes)?;
            ensure!(
                bytes.len() <= MAX_MANIFEST_BYTES,
                "source projection manifest exceeds the {MAX_MANIFEST_BYTES}-byte limit"
            );
            Ok(Some(bytes))
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).wrap_err("could not inspect source projection manifest"),
    }
}
