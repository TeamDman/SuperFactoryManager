use super::super::owned_paths::ensure_owned_directory;
#[cfg(windows)]
use super::super::owned_paths::same_path_spelling;
#[cfg(windows)]
use super::super::source_capture::SnapshotSourceCapture;
use super::BuildSnapshotReceipt;
use crate::cancellation::CancellationToken;
#[cfg(windows)]
use crate::jdk::ResolvedJava;
use crate::source_projection::checked_path::is_reparse;
use eyre::Result;
use eyre::ensure;
use std::fs;
use std::io;
use std::io::Write as _;
#[cfg(windows)]
use std::path::Path;
#[cfg(windows)]
use std::thread::sleep;
#[cfg(windows)]
use std::time::Duration;
#[cfg(windows)]
use std::time::Instant;

impl BuildSnapshotReceipt {
    #[cfg(windows)]
    pub(in crate::jar_build::build_snapshot_receipt) fn reuse_latest_for_source(
        minecraft_dir: &Path,
        cache_dir: &Path,
        project_dir: &Path,
        minecraft_version: &str,
        java: &ResolvedJava,
        identities: (&str, &str),
        cancellation_token: &CancellationToken,
    ) -> Result<Option<Self>> {
        let latest = cache_dir.join("state/latest-successful-build.json");
        match fs::symlink_metadata(&latest) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
            Ok(_) => {}
        }
        // A stale or damaged previous success cannot authorize reuse. Fresh
        // publication may still replace its latest pointer without deleting it.
        let load_started = Instant::now();
        let previous = match Self::load_receipt(&latest, minecraft_dir) {
            Ok(previous) => previous,
            Err(error) => {
                tracing::debug!(target: "sfm_build::jar_build::build_snapshot_receipt", %error, "previous build snapshot cannot be reused");
                return Ok(None);
            }
        };
        tracing::info!(
            target: "sfm_build::jar_build::build_snapshot_receipt",
            phase = "warm_snapshot_receipt_load",
            elapsed_ms = load_started.elapsed().as_millis(),
            "warm_run_stage"
        );
        if previous.cache_dir != cache_dir
            || previous.minecraft_version != minecraft_version
            || previous.sdk_identity != identities.0
            || previous.runtime_contract != identities.1
            || previous.java_major != java.major_version
            // The native project key is portable for a verified pinned SDK.
            // This snapshot also supplies Java paths to the hot-swap launch
            // consumer, so its physical launch spelling remains path-bound.
            || previous.java_executable != java.executable
            || previous.java_home != java.home
            || previous.java_version_output != java.version_output
            || previous.java_selection != java.selection
            || previous.java_pin_url != java.pin_url
            || previous.java_pin_sha512 != java.pin_sha512
        {
            return Ok(None);
        }
        let Some(mut source) = SnapshotSourceCapture::prepare(project_dir, cancellation_token)?
        else {
            return Ok(None);
        };
        let source_started = Instant::now();
        if !source.matches_snapshot(&previous, cancellation_token)? {
            return Ok(None);
        }
        tracing::info!(
            target: "sfm_build::jar_build::build_snapshot_receipt",
            phase = "warm_snapshot_source_match",
            elapsed_ms = source_started.elapsed().as_millis(),
            "warm_run_stage"
        );
        let final_started = Instant::now();
        // Source edits were checked above. The completed snapshot was fully
        // verified before its latest pointer was published; SFM never mutates
        // it afterward. A missing receipt or root still selects fresh work.
        if let Err(error) = previous.managed_recheck() {
            tracing::debug!(target: "sfm_build::jar_build::build_snapshot_receipt", %error, "previous build snapshot cannot be reused");
            return Ok(None);
        }
        tracing::info!(
            target: "sfm_build::jar_build::build_snapshot_receipt",
            phase = "warm_snapshot_final_recheck",
            elapsed_ms = final_started.elapsed().as_millis(),
            "warm_run_stage"
        );
        tracing::info!(target: "sfm_build::jar_build::build_snapshot_receipt", snapshot = %previous.snapshot_dir.display(),
            "Reusing checked successful-build snapshot for identical compiler outputs");
        Ok(Some(previous))
    }

    pub(in crate::jar_build::build_snapshot_receipt) fn publish_latest(
        &self,
        raw: &[u8],
        cancellation_token: &CancellationToken,
    ) -> Result<()> {
        cancellation_token.bail_if_cancelled()?;
        let state = self.cache_dir.join("state");
        ensure_owned_directory(&self.cache_dir, &state)?;
        #[cfg(windows)]
        let state = {
            // The owned directory may fit MAX_PATH while its latest file does not.
            // Keep Windows' verbatim canonical prefix for the atomic rename target.
            let verbatim = fs::canonicalize(&state)?;
            ensure!(
                same_path_spelling(&state, &verbatim),
                "latest success directory spelling changed"
            );
            verbatim
        };
        let latest = state.join("latest-successful-build.json");
        match fs::symlink_metadata(&latest) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            result => {
                let metadata = result?;
                ensure!(
                    metadata.is_file() && !is_reparse(&metadata),
                    "latest success is a link or nonregular file"
                );
            }
        }
        let mut temporary = tempfile::NamedTempFile::new_in(&state)?;
        temporary.write_all(raw)?;
        temporary.as_file().sync_all()?;
        ensure_owned_directory(&self.cache_dir, &state)?;
        cancellation_token.bail_if_cancelled()?;
        #[cfg(windows)]
        {
            // A concurrent path inspection can briefly hold the previous
            // latest file without delete sharing. Retry only that transient
            // Windows denial; never replace a link or nonregular target.
            let mut pending = temporary;
            for attempt in 0..32 {
                cancellation_token.bail_if_cancelled()?;
                ensure_owned_directory(&self.cache_dir, &state)?;
                match fs::symlink_metadata(&latest) {
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                    result => {
                        let metadata = result?;
                        ensure!(
                            metadata.is_file() && !is_reparse(&metadata),
                            "latest success is a link or nonregular file"
                        );
                    }
                }
                match pending.persist(&latest) {
                    Ok(_) => break,
                    Err(error) => {
                        if error.error.raw_os_error() != Some(5) || attempt == 31 {
                            return Err(error.error.into());
                        }
                        pending = error.file;
                        sleep(Duration::from_millis(2));
                    }
                }
            }
        }
        #[cfg(not(windows))]
        temporary.persist(&latest).map_err(|error| error.error)?;
        Ok(())
    }
}
