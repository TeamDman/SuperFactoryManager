use eyre::Context;
use eyre::Result;
use std::fs;
use std::fs::File;
use std::path::Path;
use tempfile::Builder;

pub(in crate::jar_build::engine) fn atomic_write_file_in_parent(
    output: &Path,
    prefix: &str,
    write: impl FnOnce(&mut File) -> Result<()>,
) -> Result<()> {
    let parent = output
        .parent()
        .ok_or_else(|| eyre::eyre!("Output path has no parent: {}", output.display()))?;
    fs::create_dir_all(parent)?;
    let mut temp = Builder::new()
        .prefix(prefix)
        .suffix(".tmp")
        .tempfile_in(parent)
        .wrap_err_with(|| format!("Failed to create temporary file in {}", parent.display()))?;
    write(temp.as_file_mut())?;
    temp.as_file()
        .sync_all()
        .wrap_err_with(|| format!("Failed to sync temporary file for {}", output.display()))?;
    temp.persist(output)
        .map_err(|error| error.error)
        .wrap_err_with(|| format!("Failed to publish {}", output.display()))?;
    Ok(())
}
