use super::owned_paths::canonical_directory;
use super::owned_paths::relative_string;
use super::snapshot_file_io::read_bounded;
use crate::cancellation::CancellationToken;
use crate::source_projection::checked_path::is_reparse;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

pub(super) const MAX_FILES: usize = 100_000;
pub(super) const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
pub(super) const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
pub(super) const ROOT_NAMES: [&str; 6] = [
    "classes",
    "staged-resources",
    "gametest/classes",
    "gametest/resources",
    "datagen/classes",
    "datagen/resources",
];

#[tracing::instrument(level = "info", skip_all, name = "snapshot_inventory")]
pub(super) fn inventory(
    root: &Path,
    skip_receipt: bool,
    cancellation_token: Option<&CancellationToken>,
) -> Result<(BTreeMap<String, String>, BTreeSet<String>)> {
    let root = canonical_directory(root)?;
    let mut files = BTreeMap::new();
    let mut directories = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut pending = Vec::new();
    let mut total = 0_u64;
    for entry in walkdir::WalkDir::new(&root)
        .follow_links(false)
        .min_depth(1)
        .max_depth(129)
    {
        if let Some(cancellation_token) = cancellation_token {
            cancellation_token.bail_if_cancelled()?;
        }
        let entry = entry?;
        let relative = relative_string(&root, entry.path())?;
        ensure!(
            names.insert(relative.to_lowercase()),
            "snapshot tree has ambiguous case-folded paths"
        );
        let metadata = fs::symlink_metadata(entry.path())?;
        ensure!(
            !is_reparse(&metadata),
            "snapshot tree contains a link or reparse point"
        );
        if metadata.is_dir() {
            directories.insert(relative);
            ensure!(
                directories.len() <= MAX_FILES,
                "snapshot directory count exceeds limit"
            );
        } else {
            ensure!(
                metadata.is_file(),
                "snapshot tree contains a nonregular file"
            );
            ensure!(
                metadata.len() <= MAX_FILE_BYTES,
                "snapshot file exceeds byte limit"
            );
            total = total
                .checked_add(metadata.len())
                .ok_or_else(|| eyre::eyre!("snapshot byte count overflow"))?;
            ensure!(
                total <= MAX_TOTAL_BYTES,
                "snapshot total exceeds byte limit"
            );
            pending.push((relative, entry.path().to_path_buf(), metadata.len()));
            ensure!(
                pending.len() <= MAX_FILES,
                "snapshot file count exceeds limit"
            );
        }
    }
    // The directory shape and bounds are admitted before parallel payload reads.
    // Preserve input order for deterministic error selection and receipt output.
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
    let hashed = {
        #[cfg(feature = "tracy")]
        let _span = tracing::info_span!("snapshot_inventory_hash").entered();
        pool.install(|| {
            use rayon::prelude::*;
            pending
                .par_iter()
                .map(|(relative, path, expected_bytes)| {
                    if let Some(cancellation_token) = cancellation_token {
                        cancellation_token.bail_if_cancelled()?;
                    }
                    let raw = read_bounded(path, MAX_FILE_BYTES)?;
                    ensure!(
                        u64::try_from(raw.len())? == *expected_bytes,
                        "snapshot file size changed during inventory"
                    );
                    Ok::<_, eyre::Report>((relative.clone(), digest(&raw)))
                })
                .collect::<Vec<_>>()
        })
    };
    for row in hashed {
        let (relative, hash) = row?;
        if !(skip_receipt && relative == "receipt.json") {
            files.insert(relative, hash);
        }
    }
    Ok((files, directories))
}
pub(super) fn add_bytes(total: &mut u64, bytes: usize) -> Result<()> {
    *total = total
        .checked_add(u64::try_from(bytes)?)
        .ok_or_else(|| eyre::eyre!("snapshot byte count overflow"))?;
    ensure!(
        *total <= MAX_TOTAL_BYTES,
        "snapshot total exceeds byte limit"
    );
    Ok(())
}

pub(super) fn digest(raw: &[u8]) -> String {
    blake3::hash(raw).to_hex().to_string()
}

pub(super) fn add_parents(directories: &mut BTreeSet<String>, relative: &str) {
    let mut current = String::new();
    for component in relative.split('/') {
        if !current.is_empty() {
            current.push('/');
        }
        current.push_str(component);
        directories.insert(current.clone());
    }
}

pub(super) fn allowed_output(path: &str, directory: bool) -> bool {
    if directory && matches!(path, "project" | "project/gametest" | "project/datagen") {
        return true;
    }
    ROOT_NAMES.iter().any(|root| {
        let prefix = format!("project/{root}");
        (directory && path == prefix)
            || path
                .strip_prefix(&prefix)
                .is_some_and(|suffix| suffix.starts_with('/'))
    })
}
