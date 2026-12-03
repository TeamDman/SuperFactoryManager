use super::named_sdk_launch::named_sdk_spelling_metadata_matches;
use super::named_sdk_launch::require_named_sdk_launch_path;
use super::named_sdk_launch::stream_named_sdk_spelling_hash;
use crate::cancellation::CancellationToken;
use crate::file_identity;
use std::fs;
use std::fs::File;
use std::path::Path;
use std::path::PathBuf;
use std::time::SystemTime;

pub(in crate::jar_build::engine) struct NamedSdkSpellingInput {
    pub(in crate::jar_build::engine) canonical_path: PathBuf,
    pub(in crate::jar_build::engine) launch_path: PathBuf,
    pub(in crate::jar_build::engine) held: File,
    pub(in crate::jar_build::engine) identity: file_identity::FileIdentity,
    pub(in crate::jar_build::engine) bytes: u64,
    pub(in crate::jar_build::engine) modified: SystemTime,
    pub(in crate::jar_build::engine) digest: blake3::Hash,
}

impl NamedSdkSpellingInput {
    pub(in crate::jar_build::engine) fn capture(
        canonical_home: &Path,
        launch_home: &Path,
        relative: &str,
        cancellation: &CancellationToken,
    ) -> eyre::Result<Self> {
        use crate::source_projection::checked_path::checked_file;
        cancellation.bail_if_cancelled()?;
        let canonical_path = checked_file(canonical_home, relative)?;
        let launch_path = checked_file(launch_home, relative)?;
        require_named_sdk_launch_path(&launch_path)?;
        eyre::ensure!(
            fs::canonicalize(&launch_path)? == fs::canonicalize(&canonical_path)?,
            "named SDK path spelling changed the selected input"
        );
        let held = File::open(&canonical_path)?;
        let metadata = held.metadata()?;
        eyre::ensure!(metadata.is_file(), "named SDK input is not a regular file");
        let identity = file_identity::file_identity(&held)?;
        let bytes = metadata.len();
        let modified = metadata.modified()?;
        let digest = stream_named_sdk_spelling_hash(&held, cancellation)?;
        let captured = Self {
            canonical_path,
            launch_path,
            held,
            identity,
            bytes,
            modified,
            digest,
        };
        captured.require_same_open_inputs()?;
        Ok(captured)
    }

    pub(in crate::jar_build::engine) fn require_same_open_inputs(&self) -> eyre::Result<()> {
        for path in [&self.canonical_path, &self.launch_path] {
            let reopened = File::open(path)?;
            eyre::ensure!(
                file_identity::file_identity(&reopened)? == self.identity
                    && named_sdk_spelling_metadata_matches(
                        &reopened.metadata()?,
                        self.bytes,
                        self.modified,
                    ),
                "named SDK input identity or metadata changed between canonical and launch spelling"
            );
        }
        eyre::ensure!(
            file_identity::file_identity(&self.held)? == self.identity
                && named_sdk_spelling_metadata_matches(
                    &self.held.metadata()?,
                    self.bytes,
                    self.modified,
                ),
            "named SDK held input changed during spelling verification"
        );
        Ok(())
    }

    pub(in crate::jar_build::engine) fn recheck(
        &self,
        cancellation: &CancellationToken,
    ) -> eyre::Result<()> {
        cancellation.bail_if_cancelled()?;
        self.require_same_open_inputs()?;
        eyre::ensure!(
            stream_named_sdk_spelling_hash(&self.held, cancellation)? == self.digest,
            "named SDK input bytes changed after spelling verification"
        );
        self.require_same_open_inputs()
    }
}
