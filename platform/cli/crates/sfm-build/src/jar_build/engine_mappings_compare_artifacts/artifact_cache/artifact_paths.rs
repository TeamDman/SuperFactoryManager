use eyre::Context as _;
use std::ffi::OsStr;
use std::fs;
use std::fs::OpenOptions;
use std::io;
use std::io::Write as _;
use std::path::Path;
use std::path::PathBuf;
use std::process::id as process_id;
use std::thread;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

pub(in crate::jar_build::engine) fn artifact_lock_path(path: &Path) -> eyre::Result<PathBuf> {
    let file_name = artifact_file_name(path)?;
    Ok(path.with_file_name(format!("{file_name}.lock")))
}

pub(in crate::jar_build::engine) fn write_unique_temp_file(
    path: &Path,
    bytes: &[u8],
) -> eyre::Result<PathBuf> {
    let parent = path
        .parent()
        .ok_or_else(|| eyre::eyre!("Path has no parent: {}", path.display()))?;
    fs::create_dir_all(parent)?;
    for _ in 0..100 {
        let temporary_path = unique_sibling_path(path, "tmp")?;
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary_path)
        {
            Ok(mut file) => {
                file.write_all(bytes)
                    .wrap_err_with(|| format!("Failed to write {}", temporary_path.display()))?;
                file.sync_all()
                    .wrap_err_with(|| format!("Failed to sync {}", temporary_path.display()))?;
                return Ok(temporary_path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(error)
                    .wrap_err_with(|| format!("Failed to create {}", temporary_path.display()));
            }
        }
    }
    Err(eyre::eyre!(
        "Could not allocate a unique temporary file for {}",
        path.display()
    ))
}

pub(in crate::jar_build::engine) fn replace_artifact_file(
    temporary_path: &Path,
    path: &Path,
) -> eyre::Result<()> {
    if path.exists() {
        fs::remove_file(path).wrap_err_with(|| format!("Failed to replace {}", path.display()))?;
    }
    // Large freshly checked JARs can be held briefly by Windows scanners after
    // the read handle closes. Keep the same verified temporary bytes and lock.
    for attempt in 0..8_u64 {
        match fs::rename(temporary_path, path) {
            Ok(()) => return Ok(()),
            Err(error) if cfg!(windows) && error.raw_os_error() == Some(32) && attempt < 7 => {
                thread::sleep(Duration::from_millis(25 * (attempt + 1)));
            }
            Err(error) => {
                return Err(error).wrap_err_with(|| {
                    format!(
                        "Failed to move downloaded file {} to {}",
                        temporary_path.display(),
                        path.display()
                    )
                });
            }
        }
    }
    unreachable!("rename loop returns on success or final error");
}

pub(super) fn unique_sibling_path(path: &Path, kind: &str) -> eyre::Result<PathBuf> {
    let file_name = artifact_file_name(path)?;
    Ok(path.with_file_name(format!(
        "{file_name}.{kind}.{}.{}",
        process_id(),
        unique_file_nonce()
    )))
}

fn unique_file_nonce() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}

pub(super) fn artifact_file_name(path: &Path) -> eyre::Result<&str> {
    path.file_name()
        .and_then(OsStr::to_str)
        .ok_or_else(|| eyre::eyre!("Path has no filename: {}", path.display()))
}
