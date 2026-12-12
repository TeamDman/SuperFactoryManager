use super::core_input_budget::MAX_CORE_FILE_BYTES;
use crate::source_projection::checked_path::checked_file;
use crate::source_projection::checked_path::is_reparse;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use std::fs;
use std::io;
use std::io::Read as _;
#[cfg(target_os = "linux")]
use std::os::unix::fs::OpenOptionsExt as _;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::Path;
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;

#[cfg_attr(
    feature = "tracy",
    tracing::instrument(
        target = "sfm_projection::source_projection::core_inputs",
        level = "info",
        skip_all,
        name = "oracle_read_selected_input"
    )
)]
pub(super) fn read_selected_input(root: &Path, relative: &str) -> Result<Vec<u8>> {
    let path = {
        #[cfg(feature = "tracy")]
        let _span = tracing::info_span!(target: "sfm_projection::source_projection::core_inputs", "oracle_validate_selected_path").entered();
        checked_file(root, relative)?
    };
    read_open_core_input(&path, relative)
}

pub(in crate::source_projection) fn open_nofollow(path: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "linux")]
    options.custom_flags(0o400_000); // O_NOFOLLOW, as for held directory reads.
    #[cfg(windows)]
    let () = {
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0);
    };
    options.open(path)
}

pub(super) fn read_open_core_input(path: &Path, relative: &str) -> Result<Vec<u8>> {
    let (file, len) = open_core_file_with_len(path, relative)?;
    read_core_file_with_len(file, len, relative)
}

pub(in crate::source_projection) fn open_core_file(
    path: &Path,
    relative: &str,
) -> Result<fs::File> {
    Ok(open_core_file_with_len(path, relative)?.0)
}

pub(super) fn open_core_file_with_len(path: &Path, relative: &str) -> Result<(fs::File, u64)> {
    #[cfg(feature = "tracy")]
    let _span = tracing::info_span!(target: "sfm_projection::source_projection::core_inputs", "oracle_open_selected_file").entered();
    let file = open_nofollow(path)
        .wrap_err_with(|| format!("cannot open selected core input `{relative}`"))?;
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && !is_reparse(&metadata),
        "selected core input is a reparse point or non-file at `{relative}`"
    );
    Ok((file, metadata.len()))
}

pub(super) fn read_core_file_with_len(file: fs::File, len: u64, relative: &str) -> Result<Vec<u8>> {
    ensure!(
        len <= MAX_CORE_FILE_BYTES,
        "core input `{relative}` exceeds the {MAX_CORE_FILE_BYTES}-byte limit"
    );
    let mut bytes = Vec::with_capacity(usize::try_from(len).unwrap_or(0));
    let () = {
        #[cfg(feature = "tracy")]
        let _span = tracing::info_span!(target: "sfm_projection::source_projection::core_inputs", "oracle_read_selected_bytes").entered();
        file.take(MAX_CORE_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .wrap_err_with(|| format!("cannot read selected core input `{relative}`"))?;
    };
    ensure!(
        bytes.len() as u64 <= MAX_CORE_FILE_BYTES,
        "core input `{relative}` exceeds the {MAX_CORE_FILE_BYTES}-byte limit"
    );
    Ok(bytes)
}
