use super::owned_paths::canonical_directory;
use super::owned_paths::checked_file;
use super::owned_paths::safe_relative;
use crate::file_identity;
use crate::source_projection::checked_path::is_reparse;
use eyre::Result;
use eyre::ensure;
use std::fs;
use std::io;
use std::io::Read as _;
use std::io::Write as _;
use std::path::Path;

/// Read a bounded, regular file without following a leaf link or Windows reparse point.
pub(crate) fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>> {
    read_bounded_impl(path, limit, false, true)
}

pub(super) fn read_bounded_verified_entry(path: &Path, limit: u64) -> Result<Vec<u8>> {
    read_bounded_impl(path, limit, false, false)
}

pub(super) fn read_bounded_latest(path: &Path, limit: u64) -> Result<Vec<u8>> {
    read_bounded_impl(path, limit, true, true)
}

fn read_bounded_impl(
    path: &Path,
    limit: u64,
    latest: bool,
    check_ancestry: bool,
) -> Result<Vec<u8>> {
    let checked_owned;
    let path = if check_ancestry {
        checked_owned = checked_file(path)?;
        checked_owned.as_path()
    } else {
        path
    };
    let mut file = if latest {
        open_latest_read(path)?
    } else {
        open_read(path)?
    };
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && !is_reparse(&metadata),
        "snapshot input is not a regular non-reparse file"
    );
    ensure!(metadata.len() <= limit, "snapshot input exceeds byte limit");
    #[cfg(not(windows))]
    let identity = file_identity::file_identity(&file)?;
    #[cfg(windows)]
    let identity = if latest {
        Some(file_identity::file_identity(&file)?)
    } else {
        None
    };
    let mut raw = Vec::with_capacity(usize::try_from(metadata.len()).unwrap_or(0));
    io::Read::by_ref(&mut file)
        .take(
            limit
                .checked_add(1)
                .ok_or_else(|| eyre::eyre!("read limit overflow"))?,
        )
        .read_to_end(&mut raw)?;
    ensure!(
        u64::try_from(raw.len())? <= limit,
        "snapshot input exceeds byte limit"
    );
    let after = file.metadata()?;
    ensure!(
        after.len() == metadata.len()
            && u64::try_from(raw.len())? == metadata.len()
            && after.modified()? == metadata.modified()?,
        "snapshot input changed while reading"
    );
    // On Windows with FILE_SHARE_READ (!latest), the open handle blocks writes,
    // renames, and deletes until close, so a second open is only required when
    // sharing allows atomic replacement (`latest`) or on non-Windows platforms.
    #[cfg(windows)]
    if let Some(expected_identity) = identity {
        checked_file(path)?;
        let reopened = open_latest_read(path)?;
        ensure!(
            file_identity::file_identity(&reopened)? == expected_identity,
            "snapshot input path was replaced while reading"
        );
    }
    #[cfg(not(windows))]
    {
        checked_file(path)?;
        let reopened = if latest {
            open_latest_read(path)?
        } else {
            open_read(path)?
        };
        ensure!(
            file_identity::file_identity(&reopened)? == identity,
            "snapshot input path was replaced while reading"
        );
    }
    Ok(raw)
}

pub(in crate::jar_build) fn open_read(path: &Path) -> Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        options.share_mode(1).custom_flags(0x0020_0000)
    };
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(0o400_000);
    }
    Ok(options.open(path)?)
}

fn open_latest_read(path: &Path) -> Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        // Only the latest pointer may be atomically replaced during a read.
        // read_bounded_impl still rejects a changed path identity.
        options.share_mode(1 | 4).custom_flags(0x0020_0000)
    };
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(0o400_000);
    }
    Ok(options.open(path)?)
}

pub(super) fn write_new(path: &Path, raw: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| eyre::eyre!("snapshot output has no parent"))?;
    canonical_directory(parent)?;
    write_new_in_verified_dir(path, raw)
}

pub(super) fn write_new_in_verified_dir(path: &Path, raw: &[u8]) -> Result<()> {
    safe_relative(
        path.file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| eyre::eyre!("snapshot output name is not UTF-8"))?,
    )?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        options.custom_flags(0x0020_0000)
    };
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(0o400_000);
    }
    let mut file = options.open(path)?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && !is_reparse(&metadata),
        "snapshot output is not a regular file"
    );
    file.write_all(raw)?;
    Ok(())
}
