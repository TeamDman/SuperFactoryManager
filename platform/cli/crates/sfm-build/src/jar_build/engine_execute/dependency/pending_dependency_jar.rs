use crate::cancellation::CancellationToken;
use eyre::Context as _;
use std::fs;
use std::fs::File;
use std::io;
use std::path::Path;
use tempfile::TempPath;
use zip::ZipArchive;

/// A sibling of the final cache entry, owned until its producer succeeds.
pub(in crate::jar_build::engine) struct PendingDependencyJar<'a> {
    pub(in crate::jar_build::engine) destination: &'a Path,
    temporary: TempPath,
}

impl<'a> PendingDependencyJar<'a> {
    pub(in crate::jar_build::engine) fn produce(
        destination: &'a Path,
        cancel: &CancellationToken,
        write: impl FnOnce(&Self) -> eyre::Result<()>,
    ) -> eyre::Result<()> {
        cancel.bail_if_cancelled()?;
        let parent = destination
            .parent()
            .ok_or_else(|| eyre::eyre!("dependency cache output lacks a parent"))?;
        fs::create_dir_all(parent)?;
        let temporary = tempfile::Builder::new()
            .prefix(".remap-")
            .suffix(".jar")
            .tempfile_in(parent)?
            .into_temp_path();
        let pending = Self {
            destination,
            temporary,
        };
        write(&pending)?;
        cancel.bail_if_cancelled()?;
        verify_complete_dependency_jar(pending.path())?;
        cancel.bail_if_cancelled()?;
        pending
            .temporary
            .persist_noclobber(destination)
            .map_err(|error| error.error)
            .wrap_err_with(|| {
                format!(
                    "could not publish dependency remap JAR {}",
                    destination.display()
                )
            })?;
        Ok(())
    }

    pub(in crate::jar_build::engine) fn path(&self) -> &Path {
        &self.temporary
    }
}

// The legacy projection-local fallback predates sealed shared remap receipts.
// Its old file-exists check could reuse a truncated JAR left by an interrupted
// SpecialSource or ZIP writer. Keep those bytes for diagnosis, but never admit
// them as a cache hit or as a completed producer result.
pub(in crate::jar_build::engine) fn verify_complete_dependency_jar(
    path: &Path,
) -> eyre::Result<()> {
    eyre::ensure!(
        fs::symlink_metadata(path)?.file_type().is_file(),
        "dependency remap output is not a regular file: {}",
        path.display()
    );
    let mut archive = ZipArchive::new(File::open(path)?)
        .wrap_err_with(|| format!("incomplete dependency remap JAR: {}", path.display()))?;
    eyre::ensure!(
        !archive.is_empty(),
        "empty dependency remap JAR: {}",
        path.display()
    );
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).wrap_err_with(|| {
            format!(
                "invalid dependency remap JAR entry #{index}: {}",
                path.display()
            )
        })?;
        io::copy(&mut entry, &mut io::sink()).wrap_err_with(|| {
            format!(
                "corrupt dependency remap JAR entry #{index}: {}",
                path.display()
            )
        })?;
    }
    Ok(())
}
