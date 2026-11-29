use super::ArtifactLockWaitPolicy;
use super::artifact_lock::open_lock_file;
use super::artifact_lock::open_lock_file_with_policy;
use super::artifact_lock::wait_for_retry;
use crate::cancellation::CancellationToken;
use eyre::Context;
use std::fs::File;
use std::fs::TryLockError;
use std::path::Path;
use std::path::PathBuf;
use std::process::id as process_id;
use std::time::Instant;

#[derive(Debug)]
pub struct ArtifactReadLock {
    file: File,
    path: PathBuf,
    artifact: String, // todo(2026-06-16) the meaning of this being a string is unclear. perhaps we need a newtype or a rename here to clarify what this represents? is this just the display name for the lock
}

impl ArtifactReadLock {
    /// # Errors
    ///
    /// Returns an error if the lock file cannot be opened or the OS lock operation fails.
    pub fn acquire(lock_path: impl AsRef<Path>, artifact: impl Into<String>) -> eyre::Result<Self> {
        let artifact = artifact.into();
        let _span = tracing::info_span!(
            "acquire_artifact_read_lock",
            artifact = %artifact,
            lock = %lock_path.as_ref().display()
        )
        .entered();
        Self::acquire_with_policy(lock_path, artifact, &ArtifactLockWaitPolicy::default())
    }

    /// # Errors
    ///
    /// Returns an error if waiting is cancelled, times out, or the OS lock operation fails.
    pub fn acquire_with_cancellation(
        lock_path: impl AsRef<Path>,
        artifact: impl Into<String>,
        cancellation_token: CancellationToken,
    ) -> eyre::Result<Self> {
        Self::acquire_with_policy(
            lock_path,
            artifact,
            &ArtifactLockWaitPolicy::default().with_cancellation(cancellation_token),
        )
    }

    /// # Errors
    ///
    /// Returns an error if the lock file cannot be opened or the OS lock operation fails.
    pub fn acquire_with_policy(
        lock_path: impl AsRef<Path>,
        artifact: impl Into<String>,
        policy: &ArtifactLockWaitPolicy,
    ) -> eyre::Result<Self> {
        let lock_path = lock_path.as_ref().to_path_buf();
        let artifact = artifact.into();
        let started = Instant::now();
        let mut last_log = Instant::now()
            .checked_sub(policy.log_interval)
            .unwrap_or_else(Instant::now);
        let file = open_lock_file_with_policy(
            &lock_path,
            &artifact,
            "shared_read",
            policy,
            started,
            &mut last_log,
        )?;
        Self::from_open_file(file, lock_path, artifact, policy, started, last_log)
    }

    /// Wait for an existing producer lock. A missing lock is a cache miss.
    #[cfg(windows)]
    ///
    /// # Errors
    /// Returns an error if the locked artifact or its identity can no longer be read.
    pub fn acquire_existing(
        lock_path: &Path,
        artifact: String,
        cancellation: &CancellationToken,
    ) -> eyre::Result<Option<Self>> {
        use std::fs::OpenOptions;
        use std::io::ErrorKind;
        use std::os::windows::fs::MetadataExt as _;
        use std::os::windows::fs::OpenOptionsExt as _;
        use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        use windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
        use windows::Win32::Storage::FileSystem::FILE_SHARE_WRITE;

        cancellation.bail_if_cancelled()?;
        let file = match OpenOptions::new()
            .read(true)
            .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE).0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(lock_path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => {
                return Err(error).wrap_err_with(|| {
                    format!("Open existing artifact lock {}", lock_path.display())
                });
            }
        };
        let metadata = file.metadata()?;
        eyre::ensure!(
            metadata.is_file() && metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0,
            "Artifact read lock is not a regular file at {}",
            lock_path.display()
        );
        let policy = ArtifactLockWaitPolicy::default().with_cancellation(cancellation.clone());
        let started = Instant::now();
        Self::from_open_file(
            file,
            lock_path.to_path_buf(),
            artifact,
            &policy,
            started,
            started,
        )
        .map(Some)
    }

    fn from_open_file(
        file: File,
        lock_path: PathBuf,
        artifact: String,
        policy: &ArtifactLockWaitPolicy,
        started: Instant,
        mut last_log: Instant,
    ) -> eyre::Result<Self> {
        loop {
            policy.bail_if_cancelled()?;
            if try_lock_shared_file(&file, &lock_path)? {
                if started.elapsed() > policy.retry_interval {
                    tracing::info!(
                        artifact = %artifact,
                        lock = %lock_path.display(),
                        waited_ms = started.elapsed().as_millis(),
                        pid = process_id(),
                        operation = "shared_read",
                        "acquired_shared_lock"
                    );
                }
                return Ok(Self {
                    file,
                    path: lock_path,
                    artifact,
                });
            }

            if last_log.elapsed() >= policy.log_interval {
                let waited = started.elapsed();
                if waited >= super::artifact_lock::SLOW_LOCK_WAIT_WARN_THRESHOLD {
                    tracing::warn!(
                        artifact = %artifact,
                        lock = %lock_path.display(),
                        waited_ms = waited.as_millis(),
                        pid = process_id(),
                        operation = "shared_read",
                        "waiting_for_shared_lock"
                    );
                } else {
                    tracing::info!(
                        artifact = %artifact,
                        lock = %lock_path.display(),
                        waited_ms = waited.as_millis(),
                        pid = process_id(),
                        operation = "shared_read",
                        "waiting_for_shared_lock"
                    );
                }
                last_log = Instant::now();
            }
            wait_for_retry(policy, started, &lock_path, &artifact, "shared_read")?;
        }
    }

    /// # Errors
    ///
    /// Returns an error if the lock file cannot be opened or the OS lock operation fails.
    pub fn try_acquire(
        lock_path: impl AsRef<Path>,
        artifact: impl Into<String>,
    ) -> eyre::Result<Option<Self>> {
        let lock_path = lock_path.as_ref().to_path_buf();
        let artifact = artifact.into();
        let file = open_lock_file(&lock_path)?;
        if try_lock_shared_file(&file, &lock_path)? {
            Ok(Some(Self {
                file,
                path: lock_path,
                artifact,
            }))
        } else {
            Ok(None)
        }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub fn artifact(&self) -> &str {
        &self.artifact
    }
}

impl Drop for ArtifactReadLock {
    fn drop(&mut self) {
        if let Err(error) = self.file.unlock() {
            tracing::warn!(
                artifact = %self.artifact,
                lock = %self.path.display(),
                error = %error,
                "failed to unlock artifact read lock"
            );
        }
    }
}

fn try_lock_shared_file(file: &File, lock_path: &Path) -> eyre::Result<bool> {
    match file.try_lock_shared() {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(error)) => Err(error).wrap_err_with(|| {
            format!(
                "Failed to acquire artifact read lock on {}",
                lock_path.display()
            )
        }),
    }
}
