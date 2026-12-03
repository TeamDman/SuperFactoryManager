use super::add_to_budget;
use super::core_selection::CoreSelection;
#[cfg(windows)]
use super::open_core_file::read_open_core_input;
#[cfg(not(windows))]
use super::open_core_file::read_selected_input;
use super::snapshot_input::SnapshotInput;
#[cfg(windows)]
use crate::source_projection::core_input_leases::DirectoryLeases;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

/// Bytes safely acquired during this invocation, never reused across commands.
/// The root binding prevents accidental reuse for a different authored tree.
#[derive(Default)]
pub(in crate::source_projection) struct CoreInputSnapshot {
    pub(super) root: Option<PathBuf>,
    pub(in crate::source_projection) files: BTreeMap<String, SnapshotInput>,
    pub(super) total_bytes: u64,
    #[cfg(windows)]
    pub(super) directories: DirectoryLeases,
}

impl CoreInputSnapshot {
    #[tracing::instrument(
        target = "sfm_projection::source_projection::core_inputs",
        level = "info",
        skip_all,
        name = "oracle_preload_selected_inputs"
    )]
    pub(in crate::source_projection) fn preload(
        &mut self,
        root: &Path,
        selection: &CoreSelection,
    ) -> Result<()> {
        self.bind_root(root)?;
        let mut seen = BTreeSet::new();
        // Keep the first output's order when several outputs share one input.
        // Failures and budget accounting remain deterministic, not race ordered.
        let missing = selection
            .inputs
            .values()
            .map(|selected| selected.input.as_str())
            .filter(|input| !self.files.contains_key(*input) && seen.insert(*input))
            .collect::<Vec<_>>();
        // At most sixty-four bounded file buffers are in flight (1 GiB), never
        // an unbounded allocation of all inputs before checking the budget.
        // The real warm-command trace identified batch barriers in this phase;
        // a wider bounded window keeps workers busy without relaxing reads.
        for batch in missing.chunks(64) {
            #[cfg(windows)]
            let reads = {
                let prepared = batch
                    .iter()
                    .map(|relative| {
                        self.directories
                            .prepare(root, relative)
                            .wrap_err_with(|| format!("cannot prepare core input `{relative}`"))
                    })
                    .collect::<Vec<_>>();
                prepared
                    .into_par_iter()
                    .zip(batch.par_iter())
                    .map(|(path, relative)| {
                        path.and_then(|path| read_open_core_input(&path, relative))
                    })
                    .collect::<Vec<_>>()
            };
            #[cfg(not(windows))]
            let reads = batch
                .par_iter()
                .map(|relative| read_selected_input(root, relative))
                .collect::<Vec<_>>();
            for (relative, bytes) in batch.iter().zip(reads) {
                self.insert(relative, bytes?)?;
            }
        }
        Ok(())
    }

    pub(super) fn bind_root(&mut self, root: &Path) -> Result<()> {
        if let Some(bound) = &self.root {
            ensure!(bound == root, "core input snapshot belongs to another root");
        } else {
            self.root = Some(root.to_owned());
        }
        Ok(())
    }

    pub(super) fn insert(&mut self, relative: &str, bytes: Vec<u8>) -> Result<&mut SnapshotInput> {
        self.total_bytes = add_to_budget(self.total_bytes, bytes.len() as u64)?;
        Ok(self
            .files
            .entry(relative.to_owned())
            .or_insert_with(|| SnapshotInput::new(bytes)))
    }

    pub(in crate::source_projection) fn read(
        &mut self,
        root: &Path,
        relative: &str,
    ) -> Result<Vec<u8>> {
        Ok(self.load_file(root, relative)?.bytes.clone())
    }

    #[cfg(test)]
    pub(in crate::source_projection) fn read_with_identity(
        &mut self,
        root: &Path,
        relative: &str,
    ) -> Result<(&[u8], &str)> {
        let file = self.load_file(root, relative)?;
        Ok((&file.bytes, file.identity()))
    }

    fn load_file(&mut self, root: &Path, relative: &str) -> Result<&SnapshotInput> {
        self.bind_root(root)?;
        if !self.files.contains_key(relative) {
            #[cfg(windows)]
            let bytes = {
                let path = self
                    .directories
                    .prepare(root, relative)
                    .wrap_err_with(|| format!("cannot prepare core input `{relative}`"))?;
                read_open_core_input(&path, relative)?
            };
            #[cfg(not(windows))]
            let bytes = read_selected_input(root, relative)?;
            self.insert(relative, bytes)?;
        }
        let input = self
            .files
            .get(relative)
            .ok_or_else(|| eyre::eyre!("snapshot input disappeared"))?;
        Ok(input)
    }
}
