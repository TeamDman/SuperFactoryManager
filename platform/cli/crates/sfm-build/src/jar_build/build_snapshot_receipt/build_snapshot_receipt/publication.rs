use super::super::BuildSnapshotPublicationRequest;
use super::super::owned_paths::canonical_directory;
use super::super::owned_paths::checked_descendant;
use super::super::owned_paths::ensure_owned_directory;
use super::super::owned_paths::relative_spelling;
use super::super::owned_paths::same_path_spelling;
use super::super::snapshot_file_io::read_bounded;
use super::super::snapshot_file_io::write_new;
use super::super::snapshot_inventory::MAX_FILE_BYTES;
use super::super::snapshot_inventory::MAX_FILES;
use super::super::snapshot_inventory::ROOT_NAMES;
use super::super::snapshot_inventory::add_bytes;
use super::super::snapshot_inventory::add_parents;
use super::super::snapshot_inventory::digest;
use super::super::snapshot_inventory::inventory;
#[cfg(windows)]
use super::super::source_capture::SnapshotSourceCapture;
use super::BuildSnapshotReceipt;
use super::SCHEMA;
use crate::cancellation::CancellationToken;
use crate::jar_build::nfrt_preparation_phase::NfrtPreparationPhase;
use crate::jdk::ResolvedJava;
use crate::source_projection::checked_path::is_reparse;
use eyre::Result;
use eyre::ensure;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;
#[cfg(windows)]
use std::process::id as process_id;

impl BuildSnapshotReceipt {
    #[cfg(test)]
    pub(crate) fn publish(
        minecraft_dir: &Path,
        cache_dir: &Path,
        minecraft_version: &str,
        java: &ResolvedJava,
        project_dir: &Path,
        sdk_identity: &str,
    ) -> Result<Self> {
        Self::publish_cancellable(
            minecraft_dir,
            cache_dir,
            minecraft_version,
            java,
            project_dir,
            (sdk_identity, "fixture-runtime-contract"),
            &CancellationToken::new(),
        )
    }

    #[cfg(test)]
    pub(crate) fn publish_cancellable(
        minecraft_dir: &Path,
        cache_dir: &Path,
        minecraft_version: &str,
        java: &ResolvedJava,
        project_dir: &Path,
        identities: (&str, &str),
        cancellation_token: &CancellationToken,
    ) -> Result<Self> {
        Self::publish_from_source_cache_cancellable(
            BuildSnapshotPublicationRequest {
                minecraft_dir,
                cache_dir,
                source_cache_dir: cache_dir,
                minecraft_version,
                java,
                project_dir,
                identities,
            },
            cancellation_token,
        )
    }

    /// Snapshot outputs remain projection-owned even when the compiler source
    /// was produced under a separately guarded, immutable native cache root.
    /// The caller must retain that source root's reader capability through this
    /// copy; the receipt itself contains only independently verified bytes.
    pub(crate) fn publish_from_source_cache_cancellable(
        request: BuildSnapshotPublicationRequest<'_>,
        cancellation_token: &CancellationToken,
    ) -> Result<Self> {
        let BuildSnapshotPublicationRequest {
            minecraft_dir,
            cache_dir,
            source_cache_dir,
            minecraft_version,
            java,
            project_dir,
            identities,
        } = request;
        cancellation_token.bail_if_cancelled()?;
        let minecraft_dir = canonical_directory(minecraft_dir)?;
        let cache_dir = canonical_directory(cache_dir)?;
        let source_cache_dir = canonical_directory(source_cache_dir)?;
        ensure!(
            !checked_descendant(&minecraft_dir, &cache_dir)?
                .as_os_str()
                .is_empty(),
            "build cache must be owned by the selected Minecraft projection"
        );
        ensure!(
            same_path_spelling(
                &canonical_directory(project_dir)?,
                &source_cache_dir.join("project")
            ),
            "build snapshot requires the selected compiler cache project directory"
        );
        #[cfg(windows)]
        if let Some(reused) = Self::reuse_latest_for_source(
            &minecraft_dir,
            &cache_dir,
            &source_cache_dir.join("project"),
            minecraft_version,
            java,
            identities,
            cancellation_token,
        )? {
            return Ok(reused);
        }
        let snapshots = cache_dir.join("build-snapshots");
        ensure_owned_directory(&cache_dir, &snapshots)?;
        let staging = tempfile::Builder::new()
            .prefix("snapshot-")
            .tempdir_in(&snapshots)?;
        let snapshot_dir = canonical_directory(staging.path())?;
        let mut receipt = Self::start_publication(
            snapshot_dir,
            minecraft_dir,
            cache_dir,
            minecraft_version,
            java,
            identities,
        )?;
        ensure_owned_directory(&receipt.snapshot_dir, &receipt.snapshot_dir.join("project"))?;
        let mut total = 0;
        let mut capture_phase = NfrtPreparationPhase::start("snapshot.capture_and_copy");
        #[cfg(windows)]
        let mut source_capture = SnapshotSourceCapture::prepare(project_dir, cancellation_token)?;
        #[cfg(windows)]
        tracing::info!(
            target: "sfm_build::jar_build::build_snapshot_receipt",
            phase = "snapshot.source_capture",
            retained_source = source_capture.is_some(),
            rust_pid = process_id(),
            "snapshot.source_capture"
        );
        #[cfg(windows)]
        if let Some(capture) = &mut source_capture {
            capture.copy_into(&mut receipt, &mut total, cancellation_token)?;
        } else {
            for root in ROOT_NAMES {
                cancellation_token.bail_if_cancelled()?;
                receipt.copy_root(project_dir, root, &mut total, cancellation_token)?;
            }
        }
        #[cfg(not(windows))]
        for root in ROOT_NAMES {
            cancellation_token.bail_if_cancelled()?;
            receipt.copy_root(project_dir, root, &mut total, cancellation_token)?;
        }
        capture_phase.work(u64::try_from(receipt.files.len())?, total);
        capture_phase.success();
        drop(capture_phase);
        receipt.finish_publication(staging, cancellation_token)?;
        // Captured Windows source objects stay held through final publication.
        #[cfg(windows)]
        drop(source_capture);
        Ok(receipt)
    }

    fn start_publication(
        snapshot_dir: PathBuf,
        minecraft_dir: PathBuf,
        cache_dir: PathBuf,
        minecraft_version: &str,
        java: &ResolvedJava,
        identities: (&str, &str),
    ) -> Result<Self> {
        let (sdk_identity, runtime_contract) = identities;
        let snapshot_id = snapshot_dir
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| eyre::eyre!("snapshot name is not UTF-8"))?
            .to_owned();
        let receipt = Self {
            schema: SCHEMA.to_owned(),
            snapshot_dir,
            minecraft_dir,
            cache_dir,
            snapshot_id,
            minecraft_version: minecraft_version.to_owned(),
            java_major: java.major_version,
            sdk_identity: sdk_identity.to_owned(),
            runtime_contract: runtime_contract.to_owned(),
            java_executable: java.executable.clone(),
            java_home: java.home.clone(),
            java_version_output: java.version_output.clone(),
            java_selection: java.selection.clone(),
            java_pin_url: java.pin_url.clone(),
            java_pin_sha512: java.pin_sha512.clone(),
            files: BTreeMap::new(),
            directories: BTreeSet::from(["project".to_owned()]),
        };
        Ok(receipt)
    }

    fn finish_publication(
        &self,
        staging: tempfile::TempDir,
        cancellation_token: &CancellationToken,
    ) -> Result<()> {
        self.validate()?;
        let raw = self.json_bytes()?;
        cancellation_token.bail_if_cancelled()?;
        write_new(&self.receipt_path(), &raw)?;
        NfrtPreparationPhase::run("snapshot.destination_verification", || self.recheck())?;
        // Keep the complete snapshot before making it discoverable. Failure to
        // replace latest leaves the previous success intact and an unused copy.
        cancellation_token.bail_if_cancelled()?;
        let _snapshot_dir = staging.keep();
        NfrtPreparationPhase::run("snapshot.publish_latest", || {
            self.publish_latest(&raw, cancellation_token)
        })?;
        Ok(())
    }

    pub(in crate::jar_build::build_snapshot_receipt) fn copy_root(
        &mut self,
        project: &Path,
        root: &str,
        total: &mut u64,
        cancellation_token: &CancellationToken,
    ) -> Result<()> {
        cancellation_token.bail_if_cancelled()?;
        // Admission binds this project to the source cache. The receipt's
        // cache owns the destination and may be a separate projection root.
        let source_owner = canonical_directory(project)?;
        let source = source_owner.join(root);
        match fs::symlink_metadata(&source) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            result => {
                let metadata = result?;
                ensure!(
                    metadata.is_dir() && !is_reparse(&metadata),
                    "build output root is a link or non-directory"
                );
            }
        }
        let source = canonical_directory(&source)?;
        ensure!(
            relative_spelling(&source_owner, &source).is_some(),
            "build output escaped project owner"
        );
        let (files, directories) = inventory(&source, false, Some(cancellation_token))?;
        let prefix = format!("project/{root}");
        let target = self.snapshot_dir.join(&prefix);
        ensure_owned_directory(&self.snapshot_dir, &target)?;
        add_parents(&mut self.directories, &prefix);
        for relative in directories {
            cancellation_token.bail_if_cancelled()?;
            let path = format!("{prefix}/{relative}");
            ensure_owned_directory(&self.snapshot_dir, &self.snapshot_dir.join(&path))?;
            self.directories.insert(path);
        }
        for (relative, hash) in files {
            cancellation_token.bail_if_cancelled()?;
            let raw = read_bounded(&source.join(&relative), MAX_FILE_BYTES)?;
            ensure!(
                digest(&raw) == hash,
                "build output changed while snapshotting"
            );
            add_bytes(total, raw.len())?;
            let path = format!("{prefix}/{relative}");
            write_new(&self.snapshot_dir.join(&path), &raw)?;
            self.files.insert(path, hash);
            ensure!(
                self.files.len() < MAX_FILES,
                "snapshot file count exceeds limit"
            );
        }
        ensure!(
            self.directories.len() <= MAX_FILES,
            "snapshot directory count exceeds limit"
        );
        Ok(())
    }
}
