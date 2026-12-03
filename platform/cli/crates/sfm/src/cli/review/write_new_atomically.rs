use eyre::Context as _;
use std::io::Write as _;
use std::path::Path;

pub(super) fn write_new_atomically(path: &Path, bytes: &[u8]) -> eyre::Result<()> {
    if path.exists() {
        return Err(eyre::eyre!(
            "refusing to replace existing release-review document {}",
            path.display()
        ));
    }
    let parent = path
        .parent()
        .ok_or_else(|| eyre::eyre!("release-review output has no parent: {}", path.display()))?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".sfm-release-review-")
        .tempfile_in(parent)
        .wrap_err_with(|| format!("could not prepare atomic write beside {}", path.display()))?;
    temporary
        .write_all(bytes)
        .wrap_err_with(|| format!("could not write release-review document {}", path.display()))?;
    temporary
        .as_file()
        .sync_all()
        .wrap_err_with(|| format!("could not flush release-review document {}", path.display()))?;
    temporary.persist_noclobber(path).map_err(|error| {
        eyre::eyre!(
            "could not atomically create release-review document {}: {}",
            path.display(),
            error.error
        )
    })?;
    Ok(())
}
