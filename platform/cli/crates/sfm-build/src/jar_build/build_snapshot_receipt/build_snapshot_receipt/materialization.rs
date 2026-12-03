use super::super::owned_paths::canonical_directory;
use super::super::owned_paths::checked_descendant;
use super::super::owned_paths::ensure_owned_directory;
use super::super::owned_paths::relative_spelling;
use super::super::snapshot_file_io::read_bounded;
use super::super::snapshot_file_io::write_new;
use super::super::snapshot_inventory::MAX_FILE_BYTES;
use super::super::snapshot_inventory::ROOT_NAMES;
use super::super::snapshot_inventory::digest;
use super::super::snapshot_inventory::inventory;
use super::BuildSnapshotReceipt;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::time::Instant;

impl BuildSnapshotReceipt {
    /// Merge admitted output roots into a new or checked empty session directory.
    /// Later roots intentionally replace same-named files from earlier roots.
    pub(crate) fn materialize_roots(&self, destination: &Path, root_names: &[&str]) -> Result<()> {
        let precheck_started = Instant::now();
        self.managed_recheck()?;
        tracing::info!(
            target: "sfm_build::jar_build::build_snapshot_receipt",
            phase = "warm_session_snapshot_precheck",
            elapsed_ms = precheck_started.elapsed().as_millis(),
            "warm_run_stage"
        );
        ensure!(!root_names.is_empty(), "runtime snapshot roots are empty");
        for root in root_names {
            ensure!(
                ROOT_NAMES.contains(root),
                "unsupported snapshot root: {root}"
            );
            ensure!(
                self.directories.contains(&format!("project/{root}")),
                "snapshot root is absent: {root}"
            );
        }
        let destination = self.prepare_materialization(destination)?;
        let mut expected = BTreeMap::new();
        let mut expected_directories = BTreeSet::new();
        let copy_started = Instant::now();
        for root in root_names {
            self.materialize_root(&destination, root, &mut expected, &mut expected_directories)?;
        }
        tracing::info!(
            target: "sfm_build::jar_build::build_snapshot_receipt",
            phase = "warm_session_copy_roots",
            elapsed_ms = copy_started.elapsed().as_millis(),
            "warm_run_stage"
        );
        let destination_started = Instant::now();
        let (files, directories) = inventory(&destination, false, None)?;
        tracing::info!(
            target: "sfm_build::jar_build::build_snapshot_receipt",
            phase = "warm_session_destination_check",
            elapsed_ms = destination_started.elapsed().as_millis(),
            "warm_run_stage"
        );
        ensure!(
            files == expected,
            "materialized session file inventory changed"
        );
        ensure!(
            directories == expected_directories,
            "materialized session directory inventory changed"
        );
        // Selected source bytes were checked during copy and the newly written
        // private tree was inventoried above. Another complete snapshot hash
        // here would repeat work without crossing a new writer boundary.
        Ok(())
    }

    fn prepare_materialization(&self, destination: &Path) -> Result<PathBuf> {
        let slots = self.minecraft_dir.join("build/sfm-runtime/slots");
        let owner = if relative_spelling(&self.cache_dir, destination).is_some() {
            &self.cache_dir
        } else {
            &slots
        };
        let relative = checked_descendant(owner, destination)?;
        ensure!(
            !relative.as_os_str().is_empty(),
            "session output cannot replace its owner"
        );
        ensure_owned_directory(&self.minecraft_dir, owner)?;
        ensure_owned_directory(owner, destination)?;
        ensure!(
            fs::read_dir(destination)?.next().is_none(),
            "session output directory must be empty"
        );
        canonical_directory(destination)
    }

    fn materialize_root(
        &self,
        destination: &Path,
        root: &str,
        expected: &mut BTreeMap<String, String>,
        expected_directories: &mut BTreeSet<String>,
    ) -> Result<()> {
        let prefix = format!("project/{root}/");
        for path in &self.directories {
            if let Some(relative) = path.strip_prefix(&prefix) {
                ensure_owned_directory(destination, &destination.join(relative))?;
                expected_directories.insert(relative.to_owned());
            }
        }
        for (path, hash) in &self.files {
            let Some(relative) = path.strip_prefix(&prefix) else {
                continue;
            };
            let raw = read_bounded(&self.snapshot_dir.join(path), MAX_FILE_BYTES)?;
            ensure!(
                digest(&raw) == *hash,
                "snapshot output changed before session copy"
            );
            let target = destination.join(relative);
            if expected.contains_key(relative) {
                // Only a file created by an earlier admitted root may be replaced.
                let previous = read_bounded(&target, MAX_FILE_BYTES)?;
                ensure!(
                    digest(&previous) == expected[relative],
                    "earlier session output changed"
                );
                fs::remove_file(&target)?;
            }
            write_new(&target, &raw)?;
            expected.insert(relative.to_owned(), hash.clone());
        }
        Ok(())
    }
}
