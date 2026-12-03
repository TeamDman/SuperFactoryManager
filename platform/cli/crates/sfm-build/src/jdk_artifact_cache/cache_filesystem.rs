use eyre::Context as _;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use std::time::Instant;

pub(super) fn require_existing_safe_cache_dir(path: &Path) -> eyre::Result<()> {
    for component_path in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let metadata = fs::symlink_metadata(component_path)?;
        eyre::ensure!(
            metadata.file_type().is_dir() && !is_reparse_point(&metadata),
            "Verified JBRSDK cache directory is not a real directory: {}",
            component_path.display()
        );
    }
    Ok(())
}

/// On Windows, freshly unpacked executables/DLLs are briefly scanned by antivirus,
/// causing directory `fs::rename` to fail transiently with `ERROR_SHARING_VIOLATION` (32)
/// or `ERROR_ACCESS_DENIED` (5). Retry briefly with backoff before giving up.
pub(super) fn rename_directory_with_windows_retry(from: &Path, to: &Path) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut attempt = 0_u32;
    loop {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(error)
                if cfg!(windows)
                    && matches!(error.raw_os_error(), Some(5 | 32))
                    && Instant::now() < deadline =>
            {
                attempt += 1;
                let delay =
                    Duration::from_millis(100_u64.saturating_mul(u64::from(attempt)).min(500));
                if attempt == 1 || attempt.is_multiple_of(5) {
                    tracing::warn!(
                        target: "sfm_build::jdk_artifact_cache",
                        from = %from.display(),
                        to = %to.display(),
                        attempt,
                        os_error = ?error.raw_os_error(),
                        "Transient Windows sharing violation publishing JBRSDK directory; retrying"
                    );
                }
                thread::sleep(delay);
            }
            Err(error) => return Err(error),
        }
    }
}

pub(super) fn ensure_safe_cache_dir(path: &Path) -> eyre::Result<()> {
    check_cache_dir(path, true)
}

pub(super) fn check_cache_dir(path: &Path, create: bool) -> eyre::Result<()> {
    if !path.is_absolute() {
        eyre::bail!("JBRSDK cache path must be absolute: {}", path.display());
    }
    for component_path in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        match fs::symlink_metadata(component_path) {
            Ok(metadata) => {
                if !metadata.file_type().is_dir() || is_reparse_point(&metadata) {
                    eyre::bail!(
                        "JBRSDK cache directory is not a real directory: {}",
                        component_path.display()
                    );
                }
            }
            Err(error) if create && error.kind() == io::ErrorKind::NotFound => {
                fs::create_dir(component_path).wrap_err_with(|| {
                    format!(
                        "Failed to create JBRSDK cache directory {}",
                        component_path.display()
                    )
                })?;
            }
            Err(error) => {
                return Err(error).wrap_err_with(|| {
                    format!(
                        "Failed to inspect JBRSDK cache directory {}",
                        component_path.display()
                    )
                });
            }
        }
    }
    Ok(())
}

pub(super) fn is_reparse_point(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

pub(super) fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.file_type().is_dir() && !is_reparse_point(&metadata))
}

pub(super) fn is_real_file(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.file_type().is_file() && !is_reparse_point(&metadata))
}

/// Windows publication APIs need a verbatim destination for long, checked cache
/// roots. Resolve only the existing parent; the final leaf must remain absent.
pub(super) fn publish_destination(path: &Path) -> eyre::Result<PathBuf> {
    #[cfg(windows)]
    {
        let parent = path
            .parent()
            .ok_or_else(|| eyre::eyre!("JBRSDK publication has no parent"))?;
        let leaf = path
            .file_name()
            .ok_or_else(|| eyre::eyre!("JBRSDK publication has no leaf"))?;
        Ok(fs::canonicalize(parent)?.join(leaf))
    }
    #[cfg(not(windows))]
    {
        Ok(path.to_path_buf())
    }
}
