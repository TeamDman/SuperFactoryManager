//! Locally recorded compilation output integrity, separate from fresh NFRT evidence.
//! This detects stale/edited/missing/extra output bytes; a writable receipt does
//! not authenticate production against a writer replacing receipt and payload.
//! Callers hold the project producer lock. Interrupted manifest writes are misses.

#[cfg(not(windows))]
use crate::file_identity;
use rayon::prelude::IntoParallelRefIterator as _;
use rayon::prelude::ParallelIterator as _;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
#[cfg(windows)]
use std::os::windows::io::AsRawHandle as _;
#[cfg(windows)]
use std::ptr::from_mut;
use std::time::Instant;
#[cfg(windows)]
use windows::Win32::Foundation::HANDLE;
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::FILE_STANDARD_INFO;
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::FileStandardInfo;
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::GetFileInformationByHandleEx;
#[path = "compilation_output_entry.rs"]
mod compilation_output_entry;
#[path = "compilation_output_manifest.rs"]
mod compilation_output_manifest;
#[cfg(test)]
#[path = "project_compilation_cache_tests.rs"]
mod tests;

use compilation_output_entry::CompilationOutputEntry;
use compilation_output_manifest::CompilationOutputManifest;
use eyre::Result;
use eyre::ensure;
use sha2::Digest;
use sha2::Sha256;
use std::fs;
use std::io::Read;
use std::io::Write;
#[cfg(windows)]
use std::os::windows::fs::MetadataExt as _;
use std::path::Path;
use std::path::PathBuf;

const MAX_FILES: usize = 32_768;
const MAX_FILE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 8 * 1024 * 1024;

fn manifest_path(state: &Path) -> PathBuf {
    state.with_extension("outputs.json")
}

/// Keeps the output hashes from the inventory verified under the legacy recipe lock.
#[cfg(windows)]
pub(super) fn rekey_inventory(verified: &[u8], previous: &str, current: &str) -> Result<Vec<u8>> {
    let mut manifest: CompilationOutputManifest = facet_json::from_slice(verified)?;
    ensure!(
        manifest.schema == "sfm:local_compilation_outputs@1"
            && manifest.input_fingerprint == previous,
        "Verified Forge inventory does not belong to its previous recipe"
    );
    current.clone_into(&mut manifest.input_fingerprint);
    Ok(facet_json::to_string(&manifest)?.into_bytes())
}

#[cfg(any(test, windows))]
pub(super) fn record(
    cache: &Path,
    state: &Path,
    fingerprint: &str,
    roots: &[(&str, &Path)],
    check: impl Fn() -> Result<()>,
) -> Result<()> {
    record_with_files(cache, state, fingerprint, roots, &[], check)
}

#[cfg(any(test, windows))]
pub(super) fn record_with_files(
    cache: &Path,
    state: &Path,
    fingerprint: &str,
    roots: &[(&str, &Path)],
    files: &[(&str, &Path)],
    check: impl Fn() -> Result<()>,
) -> Result<()> {
    record_admitted(cache, state, fingerprint, roots, files, &check, &check)
}

pub(super) fn record_admitted(
    cache: &Path,
    state: &Path,
    fingerprint: &str,
    roots: &[(&str, &Path)],
    files: &[(&str, &Path)],
    check: impl Fn() -> Result<()>,
    admit: impl Fn() -> Result<()>,
) -> Result<()> {
    check()?;
    checked_location(
        cache,
        state
            .parent()
            .ok_or_else(|| eyre::eyre!("Missing state parent"))?,
    )?;
    let manifest = CompilationOutputManifest {
        schema: schema(files).to_owned(),
        input_fingerprint: fingerprint.to_owned(),
        outputs: inventory(cache, roots, files, &check)?,
    };
    let text = facet_json::to_string(&manifest)?;
    ensure!(
        text.len() as u64 <= MAX_MANIFEST_BYTES,
        "Compilation inventory is oversized"
    );
    let path = manifest_path(state);
    check()?;
    admit()?;
    write_record(cache, state, b"sfm:compilation_inventory_incomplete@1")?;
    write_record(cache, &path, text.as_bytes())?;
    admit()?;
    write_record(cache, state, fingerprint.as_bytes())?;
    Ok(())
}

pub(super) fn write_record(cache: &Path, path: &Path, bytes: &[u8]) -> Result<()> {
    checked_location(
        cache,
        path.parent()
            .ok_or_else(|| eyre::eyre!("Missing record parent"))?,
    )?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        options.share_mode(1).custom_flags(0x0020_0000)
    };
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(0o400_000)
    };
    let mut output = options.open(path)?;
    ensure!(
        regular(&output.metadata()?),
        "Unsafe compilation manifest destination"
    );
    single_link(&output)?;
    checked_location(cache, path)?;
    output.set_len(0)?;
    output.write_all(bytes)?;
    output.flush()?;
    Ok(())
}

pub(super) fn invalidate(cache: &Path, state: &Path, check: impl Fn() -> Result<()>) -> Result<()> {
    check()?;
    write_record(cache, state, b"sfm:unbound_java_inputs@1")
}

/// Warm lookup trusts content recorded at publication. Doctor uses `matches` to reread the bytes.
pub(super) fn completed_payload(entry: &Path, fingerprint: &str) -> Result<bool> {
    let state = entry.join("inputs.sha256");
    let manifest_path = manifest_path(&state);
    if !state.try_exists()? || !manifest_path.try_exists()? {
        return Ok(false);
    }
    let mut marker = Vec::new();
    open_read(&state)?.take(129).read_to_end(&mut marker)?;
    if marker != fingerprint.as_bytes() {
        return Ok(false);
    }
    let mut raw = Vec::new();
    open_read(&manifest_path)?
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut raw)?;
    if raw.len() as u64 > MAX_MANIFEST_BYTES {
        return Ok(false);
    }
    let Ok(manifest) = facet_json::from_slice::<CompilationOutputManifest>(&raw) else {
        return Ok(false);
    };
    if manifest.schema != "sfm:local_compilation_outputs@1"
        || manifest.input_fingerprint != fingerprint
        || manifest.outputs.is_empty()
    {
        return Ok(false);
    }
    let mut roles = BTreeSet::new();
    let payload = entry.join("payload");
    for output in &manifest.outputs {
        let Some(role) = output.relative_path.strip_prefix("payload/") else {
            return Ok(false);
        };
        if role.is_empty()
            || !role
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
            || matches!(role, "." | "..")
            || !roles.insert(role)
        {
            return Ok(false);
        }
        let file = payload.join(role);
        if !file.try_exists()? || open_read(&file)?.metadata()?.len() != output.bytes {
            return Ok(false);
        }
    }
    Ok(fs::read_dir(payload)?.count() == roles.len())
}

pub(super) fn matches(
    cache: &Path,
    state: &Path,
    fingerprint: &str,
    roots: &[(&str, &Path)],
    check: impl Fn() -> Result<()>,
) -> Result<bool> {
    matches_with_files(cache, state, fingerprint, roots, &[], check)
}

fn schema(files: &[(&str, &Path)]) -> &'static str {
    if files.is_empty() {
        "sfm:local_compilation_outputs@1"
    } else {
        "sfm:local_compilation_outputs@2"
    }
}

pub(super) fn matches_with_files(
    cache: &Path,
    state: &Path,
    fingerprint: &str,
    roots: &[(&str, &Path)],
    files: &[(&str, &Path)],
    check: impl Fn() -> Result<()>,
) -> Result<bool> {
    check()?;
    let result = checked_matches(cache, state, fingerprint, roots, files, &check);
    // Cancellation remains an error; damaged old output inventories are misses.
    check()?;
    match result {
        Ok(hit) => Ok(hit),
        Err(error) => {
            tracing::debug!(%error, "Local javac output inventory miss");
            Ok(false)
        }
    }
}

fn checked_matches(
    cache: &Path,
    state: &Path,
    fingerprint: &str,
    roots: &[(&str, &Path)],
    files: &[(&str, &Path)],
    check: &impl Fn() -> Result<()>,
) -> Result<bool> {
    let state_file = open_read(state)?;
    let state_metadata = state_file.metadata()?;
    ensure!(
        regular(&state_metadata) && state_metadata.len() <= 4096,
        "Unsafe compiler input state"
    );
    let mut state_bytes = Vec::new();
    state_file.take(4097).read_to_end(&mut state_bytes)?;
    if state_bytes != fingerprint.as_bytes() {
        return Ok(false);
    }
    let path = manifest_path(state);
    checked_location(cache, &path)?;
    let file = open_read(&path)?;
    let metadata = file.metadata()?;
    ensure!(
        regular(&metadata) && metadata.len() <= MAX_MANIFEST_BYTES,
        "Unsafe compilation inventory"
    );
    let mut bytes = Vec::new();
    file.take(MAX_MANIFEST_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 == metadata.len(),
        "Compilation inventory changed during read"
    );
    let manifest: CompilationOutputManifest = facet_json::from_slice(&bytes)?;
    if manifest.schema != schema(files)
        || manifest.input_fingerprint != fingerprint
        || manifest.outputs.len() > MAX_FILES
    {
        return Ok(false);
    }
    let actual = inventory(cache, roots, files, check)?;
    Ok(actual == manifest.outputs)
}

fn checked_location(cache: &Path, path: &Path) -> Result<()> {
    ensure!(
        fs::canonicalize(path)?.starts_with(fs::canonicalize(cache)?),
        "Compilation output escaped cache"
    );
    Ok(())
}

fn regular(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        metadata.is_file() && metadata.file_attributes() & 0x400 == 0
    }
    #[cfg(not(windows))]
    {
        metadata.is_file() && !metadata.is_symlink()
    }
}

pub(super) fn open_read(path: &Path) -> Result<fs::File> {
    let (file, _) = open_read_with_metadata(path)?;
    Ok(file)
}

fn open_read_with_metadata(path: &Path) -> Result<(fs::File, fs::Metadata)> {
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
        options.custom_flags(0o400_000)
    };
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    ensure!(regular(&metadata), "Unsafe compilation input");
    single_link(&file)?;
    Ok((file, metadata))
}

#[cfg(windows)]
fn single_link(file: &fs::File) -> Result<()> {
    let mut information = FILE_STANDARD_INFO::default();
    // SAFETY: the live file owns this handle and the initialized output
    // buffer has exactly the FILE_STANDARD_INFO size requested here.
    unsafe {
        GetFileInformationByHandleEx(
            HANDLE(file.as_raw_handle()),
            FileStandardInfo,
            from_mut(&mut information).cast(),
            u32::try_from(size_of_val(&information))?,
        )
    }?;
    ensure!(
        information.NumberOfLinks == 1,
        "Hardlinked compiler cache record or output"
    );
    Ok(())
}

#[cfg(unix)]
fn single_link(file: &fs::File) -> Result<()> {
    use std::os::unix::fs::MetadataExt as _;
    ensure!(
        file.metadata()?.nlink() == 1,
        "Hardlinked compiler cache record or output"
    );
    Ok(())
}

#[cfg(not(any(windows, unix)))]
fn single_link(_file: &fs::File) -> Result<()> {
    Ok(())
}

fn inventory(
    cache: &Path,
    roots: &[(&str, &Path)],
    files: &[(&str, &Path)],
    check: &impl Fn() -> Result<()>,
) -> Result<Vec<CompilationOutputEntry>> {
    let started = Instant::now();
    let mut paths = BTreeMap::new();
    let mut visited = 0_usize;
    for (name, root) in roots {
        ensure!(
            !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
            "Unsafe compilation output label"
        );
        checked_location(cache, root)?;
        collect(root, root, name, &mut paths, &mut visited, check)?;
    }
    for (label, path) in files {
        ensure!(
            !label.is_empty()
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_'),
            "unsafe explicit output label"
        );
        checked_location(cache, path)?;
        ensure!(
            regular(&fs::symlink_metadata(path)?),
            "explicit compilation output must be a regular file"
        );
        ensure!(
            paths
                .insert(format!("{label}/__file__"), path.to_path_buf())
                .is_none(),
            "duplicate explicit compilation output"
        );
    }
    let items: Vec<(String, PathBuf)> = paths.into_iter().collect();
    let mut entries = Vec::with_capacity(items.len());
    let mut total = 0_u64;
    for chunk in items.chunks(256) {
        check()?;
        let chunk_entries = chunk
            .par_iter()
            .map_init(
                || vec![0_u8; 64 * 1024],
                |buffer, (relative_path, path)| {
                    hash_inventory_file(relative_path.clone(), path, buffer)
                },
            )
            .collect::<Vec<Result<CompilationOutputEntry>>>();
        for entry in chunk_entries {
            let entry = entry?;
            total = total
                .checked_add(entry.bytes)
                .ok_or_else(|| eyre::eyre!("Compilation outputs are oversized"))?;
            ensure!(
                total <= MAX_TOTAL_BYTES,
                "Compilation outputs are oversized"
            );
            entries.push(entry);
        }
    }
    tracing::info!(
        phase = "project_compilation.output_inventory",
        elapsed_us = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX),
        files = entries.len(),
        bytes = total,
        measurement = "wall_duration",
        "Verified local compilation output inventory"
    );
    Ok(entries)
}

fn hash_inventory_file(
    relative_path: String,
    path: &Path,
    buffer: &mut [u8],
) -> Result<CompilationOutputEntry> {
    let (mut file, metadata) = open_read_with_metadata(path)?;
    ensure!(
        metadata.len() <= MAX_FILE_BYTES,
        "Unsafe or oversized compilation output"
    );
    #[cfg(not(windows))]
    let identity = file_identity::file_identity(&file)?;
    let mut bytes = 0_u64;
    let mut hash = Sha256::new();
    loop {
        let count = file.read(buffer)?;
        if count == 0 {
            break;
        }
        bytes += count as u64;
        ensure!(
            bytes <= metadata.len(),
            "Compilation output grew during inventory"
        );
        hash.update(&buffer[..count]);
    }
    ensure!(
        bytes == metadata.len(),
        "Compilation output changed during inventory"
    );
    #[cfg(not(windows))]
    {
        ensure!(
            file.metadata()?.len() == bytes,
            "Compilation output changed during inventory"
        );
        let (reopened, reopened_metadata) = open_read_with_metadata(path)?;
        ensure!(
            file_identity::file_identity(&reopened)? == identity
                && reopened_metadata.len() == bytes,
            "compilation output pathname changed during inventory"
        );
    }
    Ok(CompilationOutputEntry {
        relative_path,
        bytes,
        sha256: format!("{:x}", hash.finalize()),
    })
}

fn collect(
    root: &Path,
    directory: &Path,
    label: &str,
    paths: &mut BTreeMap<String, PathBuf>,
    visited: &mut usize,
    check: &impl Fn() -> Result<()>,
) -> Result<()> {
    check()?;
    ensure!(
        directory.strip_prefix(root)?.components().count() <= 64,
        "Compilation output tree is too deep"
    );
    let metadata = fs::symlink_metadata(directory)?;
    #[cfg(windows)]
    ensure!(
        metadata.file_attributes() & 0x400 == 0,
        "Reparse compilation output directory"
    );
    ensure!(
        metadata.is_dir() && !metadata.is_symlink(),
        "Unsafe compilation output directory"
    );
    for entry in fs::read_dir(directory)? {
        check()?;
        *visited += 1;
        ensure!(*visited <= MAX_FILES, "Too many compilation output entries");
        let path = entry?.path();
        let metadata = fs::symlink_metadata(&path)?;
        if metadata.is_dir() {
            collect(root, &path, label, paths, visited, check)?;
        } else {
            ensure!(regular(&metadata), "Unsafe compilation output entry");
            let relative = path
                .strip_prefix(root)?
                .to_str()
                .ok_or_else(|| eyre::eyre!("Non-UTF8 compilation output"))?
                .replace('\\', "/");
            ensure!(
                paths.insert(format!("{label}/{relative}"), path).is_none(),
                "Duplicate compilation output"
            );
            ensure!(paths.len() <= MAX_FILES, "Too many compilation outputs");
        }
    }
    Ok(())
}
