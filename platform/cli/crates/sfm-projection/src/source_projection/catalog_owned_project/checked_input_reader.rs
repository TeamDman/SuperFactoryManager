use super::generated_source_inventory::add_budget;
#[cfg(not(windows))]
use crate::source_projection::checked_path::checked_file;
use crate::source_projection::checked_path::is_reparse;
#[cfg(windows)]
use crate::source_projection::core_input_leases::DirectoryLeases;
use crate::source_projection::core_inputs::MAX_CORE_FILE_BYTES;
use crate::source_projection::preparation_progress::ProjectionPreparationPhase;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use rayon::prelude::*;
#[cfg(windows)]
use std::collections::HashSet;
use std::fs;
use std::io::Read as _;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::Path;
use std::path::PathBuf;
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;

const RECHECK_BATCH_FILES: usize = 32;

/// One read pass shares held ancestry, never file contents or metadata across
/// rechecks. On Windows the existing leases prevent rename/reparse swaps;
/// other platforms retain the existing per-read path checks.
#[derive(Default)]
pub(super) struct CheckedInputReader {
    #[cfg(windows)]
    directories: DirectoryLeases,
}

impl CheckedInputReader {
    fn prepare_path(&mut self, root: &Path, relative: &str) -> Result<PathBuf> {
        #[cfg(windows)]
        let path = self.directories.prepare(root, relative)?;
        #[cfg(not(windows))]
        let path = checked_file(root, relative)?;
        Ok(path)
    }

    pub(super) fn read(&mut self, root: &Path, relative: &str, limit: u64) -> Result<Vec<u8>> {
        let path = self.prepare_path(root, relative)?;
        read_prepared_catalog_input(&path, relative, limit)
    }

    pub(super) fn verify_expected(
        &mut self,
        pool: &rayon::ThreadPool,
        root: &Path,
        inputs: &[(&str, &[u8])],
        phase: &mut ProjectionPreparationPhase<'_>,
        mismatch: &str,
    ) -> Result<()> {
        phase.set_total(
            inputs.len(),
            inputs.iter().map(|(_, bytes)| bytes.len() as u64).sum(),
        );
        tracing::info!(
            target: "sfm_projection::source_projection::catalog_owned_project",
            files = inputs.len(),
            parallel_reads = pool.current_num_threads(),
            "Verifying fresh catalog file bytes with bounded workers"
        );
        let mut total = 0_u64;
        #[cfg(windows)]
        let mut leased_parents: HashSet<&str> = HashSet::new();
        for batch in inputs.chunks(RECHECK_BATCH_FILES) {
            let read_and_compare = |path: Result<PathBuf>, relative: &str, expected: &[u8]| {
                let actual = read_prepared_catalog_input(&path?, relative, MAX_CORE_FILE_BYTES)?;
                ensure!(actual.as_slice() == expected, "{mismatch}: {relative}");
                // Drop each bounded buffer on its worker; at most one
                // batch of bounded buffers coexists at a time.
                Ok(actual.len())
            };
            // Parent-held leases survive all batches and the caller's final
            // membership checks. Workers never own or drop ancestry guards.
            #[cfg(windows)]
            let results = {
                let prepared = batch
                    .iter()
                    .map(|(relative, _)| {
                        let parent = relative.rsplit_once('/').map_or("", |(dir, _)| dir);
                        if leased_parents.insert(parent) {
                            self.prepare_path(root, relative)
                        } else {
                            Ok(root.join(relative))
                        }
                    })
                    .collect::<Vec<_>>();
                pool.install(|| {
                    prepared
                        .into_par_iter()
                        .zip(batch.par_iter())
                        .map(|(path, (relative, expected))| {
                            read_and_compare(path, relative, expected)
                        })
                        .collect::<Vec<Result<usize>>>()
                })
            };
            #[cfg(not(windows))]
            let results = pool.install(|| {
                batch
                    .par_iter()
                    .map(|(relative, expected)| {
                        // Other platforms retain fresh per-read ancestry checks
                        // on the worker, immediately before opening the leaf.
                        read_and_compare(checked_file(root, relative), relative, expected)
                    })
                    .collect::<Vec<Result<usize>>>()
            });
            // Indexed collection preserves the original deterministic first
            // error, aggregate byte budget and progress order.
            for result in results {
                let bytes = result?;
                add_budget(&mut total, bytes)?;
                phase.checked_file(bytes);
            }
        }
        Ok(())
    }
}

#[cfg_attr(
    feature = "tracy",
    tracing::instrument(
        target = "sfm_projection::source_projection::catalog_owned_project",
        name = "catalog.read_checked",
        level = "info",
        skip_all
    )
)]
#[cfg(test)]
pub(super) fn read_checked(root: &Path, relative: &str, limit: u64) -> Result<Vec<u8>> {
    CheckedInputReader::default().read(root, relative, limit)
}

fn read_prepared_catalog_input(path: &Path, relative: &str, limit: u64) -> Result<Vec<u8>> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    let () = {
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0);
    };
    let file = options
        .open(path)
        .wrap_err_with(|| format!("cannot read catalog-owned input `{relative}`"))?;
    read_catalog_file(&file, relative, limit)
}

fn read_catalog_file(file: &fs::File, relative: &str, limit: u64) -> Result<Vec<u8>> {
    let metadata = file.metadata()?;
    ensure!(
        metadata.is_file() && !is_reparse(&metadata),
        "catalog-owned input is a reparse point or non-file: {relative}"
    );
    ensure!(
        metadata.len() <= limit,
        "catalog-owned input exceeds byte limit: {relative}"
    );
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= limit,
        "catalog-owned input grew beyond byte limit: {relative}"
    );
    Ok(bytes)
}
