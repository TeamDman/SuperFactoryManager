//! Checksum-verified local archive cache for exact JBRSDK pins.
//! Runtime selection and activation are deliberately separate from acquisition.

#[path = "jdk_tar.rs"]
mod linux_tar;

#[cfg(all(test, target_os = "linux"))]
pub(crate) fn sdk_tar_test_fixture() -> Vec<u8> {
    linux_tar::fixture(true)
}

use crate::artifact_lock::ArtifactLock;
use crate::duration_watchdog::DurationWatchdogGuard;
use crate::duration_watchdog::expected_duration_for_phase;
use crate::file_identity;
use crate::jdk_install_control::InstallControl;
use crate::toolchain_lockfile_schema::version::v4::JdkArtifactV4;
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
use eyre::Context;
use linux_tar::Operation as TarOperation;
use reqwest::blocking;
use sha2::Digest;
use sha2::Sha512;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
#[cfg(windows)]
use std::ffi::OsString;
use std::fs::File;
use std::fs::OpenOptions;
use std::fs::{self};
use std::io::Read;
use std::io::Seek;
use std::io::Write;
use std::io::{self};
use std::path::Path;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use std::time::Instant;
#[cfg(windows)]
use std::time::SystemTime;
use zip::ZipArchive;
use zip::read::ZipFile;
const MAX_ARCHIVE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_EXTRACTED_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const MAX_ZIP_ENTRIES: usize = 100_000;
const RECEIPT_NAME: &str = ".sfm-jbrsdk-receipt";
const SEALED_RECEIPT_SCHEMA: &str = "sfm-jbrsdk-sealed-v2\n";
/// Paths for one validated `JetBrains` distribution. Its checksum authenticates the download.
pub(crate) struct JdkCachePaths {
    pub(crate) archive: PathBuf,
    pub(crate) home: PathBuf,
    seal: PathBuf,
    lock: PathBuf,
}

impl JdkCachePaths {
    pub(crate) fn new(
        cache: &Path,
        pin: &JdkPinV4,
        artifact: &JdkArtifactV4,
    ) -> eyre::Result<Self> {
        verify_archive_identity(pin, artifact)?;
        eyre::ensure!(
            pin.artifacts.contains(artifact),
            "SDK archive is absent from its selected pin"
        );
        let name = format!(
            "{}-{}-{}-{}-{}",
            pin.vendor, pin.flavor, pin.version, artifact.platform, pin.build
        );
        let installs = cache.join("installs");
        Ok(Self {
            archive: cache.join("archives").join(archive_name(&name, artifact)),
            home: installs.join(&name),
            seal: installs.join(format!("{name}.sealed")),
            lock: cache.join("locks").join(format!("{name}.lock")),
        })
    }

    fn legacy(cache: &Path, artifact: &JdkArtifactV4) -> Self {
        // Caller has validated the SHA-512 spelling before legacy lookup.
        let sha = artifact.sha512.to_ascii_lowercase();
        let install = format!("v2-{}", &sha[..64]);
        Self {
            archive: cache.join("archives").join(archive_name(&sha, artifact)),
            home: cache.join("installs").join(&install),
            seal: cache.join("installs").join(format!("{install}.sealed")),
            lock: cache.join("locks").join(format!("{sha}.lock")),
        }
    }

    /// A read-only check may use an existing completed legacy installation.
    pub(crate) fn existing(
        cache: &Path,
        pin: &JdkPinV4,
        artifact: &JdkArtifactV4,
    ) -> eyre::Result<Self> {
        let named = Self::new(cache, pin, artifact)?;
        if named.home.try_exists()? {
            return Ok(named);
        }
        let legacy = Self::legacy(cache, artifact);
        if legacy.home.try_exists()? {
            Ok(legacy)
        } else {
            Ok(named)
        }
    }

    fn adopt_archive(&self, old_archive: &Path) -> eyre::Result<()> {
        if !self.archive.try_exists()? {
            eyre::ensure!(
                is_real_file(old_archive),
                "Legacy SDK archive is not a regular file"
            );
            let destination = publish_destination(&self.archive)?;
            match fs::hard_link(old_archive, &destination) {
                Ok(()) => (),
                #[cfg(windows)]
                Err(error) if error.raw_os_error() == Some(32) => {
                    let mut copy = tempfile::NamedTempFile::new_in(
                        destination
                            .parent()
                            .ok_or_else(|| eyre::eyre!("archive directory"))?,
                    )?;
                    io::copy(&mut open_held_archive(old_archive)?, copy.as_file_mut())?;
                    copy.as_file_mut().sync_all()?;
                    copy.persist_noclobber(destination)?;
                }
                Err(error) => {
                    return Err(error).wrap_err_with(|| {
                        format!("Failed to adopt SDK archive {}", old_archive.display())
                    });
                }
            }
        }
        Ok(())
    }

    /// Give old cache entries their named locations without redownloading or moving a running JDK.
    fn adopt(&self, cache: &Path, pin: &JdkPinV4, artifact: &JdkArtifactV4) -> eyre::Result<()> {
        if self.archive.try_exists()? && self.home.try_exists()? {
            return Ok(());
        }
        let old = Self::legacy(cache, artifact);
        if !old.archive.try_exists()? {
            return Ok(());
        }
        let _old_lock =
            ArtifactLock::acquire(&old.lock, format!("existing JBRSDK {}", pin.version))?;
        self.adopt_archive(&old.archive)?;
        if self.home.try_exists()? || !old.home.try_exists()? {
            return Ok(());
        }
        let expected_receipt = receipt(pin, artifact);
        let expected_seal = format!("{SEALED_RECEIPT_SCHEMA}{expected_receipt}");
        if !read_seal(&old.seal, &expected_seal)? {
            return Ok(());
        }
        check_installed_receipt(&old.home, artifact, &expected_receipt)?;
        // A partially migrated cache may already contain a separate archive at the named path.
        let mut named_archive = open_held_archive(&self.archive)?;
        let old_archive = open_held_archive(&old.archive)?;
        if file_identity::file_identity(&named_archive)?
            != file_identity::file_identity(&old_archive)?
        {
            verify_archive_sha512(&mut named_archive, &artifact.sha512.to_ascii_lowercase())?;
        }
        #[cfg(unix)]
        let original_tree = old.home.canonicalize()?;
        let stage = tempfile::Builder::new()
            .prefix(".sfm-jbrsdk-adopt.")
            .tempdir_in(
                self.home
                    .parent()
                    .ok_or_else(|| eyre::eyre!("install slot has a parent"))?,
            )?;
        let tree = stage.path().join("home");
        fs::create_dir(&tree)?;
        for entry in walkdir::WalkDir::new(&old.home)
            .follow_links(false)
            .min_depth(1)
        {
            let entry = entry?;
            let destination = tree.join(entry.path().strip_prefix(&old.home)?);
            let kind = entry.file_type();
            if kind.is_dir() && !is_reparse_point(&entry.metadata()?) {
                fs::create_dir(&destination)?;
            } else if kind.is_file() && !is_reparse_point(&entry.metadata()?) {
                match fs::hard_link(entry.path(), &destination) {
                    Ok(()) => (),
                    #[cfg(windows)]
                    Err(error) if error.raw_os_error() == Some(32) => {
                        // A running JVM may hold the old file open without write sharing.
                        fs::copy(entry.path(), &destination)?;
                    }
                    Err(error) => return Err(error).wrap_err("Failed to adopt installed SDK file"),
                }
            } else {
                #[cfg(unix)]
                if kind.is_symlink() && is_linux_tar(artifact) {
                    let target = fs::read_link(entry.path())?;
                    eyre::ensure!(
                        target.is_relative()
                            && entry.path().canonicalize()?.starts_with(&original_tree),
                        "Legacy SDK link escapes its installation: {}",
                        entry.path().display()
                    );
                    std::os::unix::fs::symlink(target, &destination)?;
                    continue;
                }
                eyre::bail!(
                    "Unexpected special file in legacy SDK installation: {}",
                    entry.path().display()
                );
            }
        }
        rename_directory_with_windows_retry(&tree, &publish_destination(&self.home)?)?;
        write_seal(&self.seal, &expected_seal)?;
        Ok(())
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "jdk_install_lifecycle_tests.rs"]
mod install_tests;

// A completed install is immutable to SFM writers and sealed after full
// ZIP comparison. Normal reuse holds launch-critical paths and compares only
// direct member names/kinds of their held directories; no child payloads or
// recursive trees are read. Explicit audit performs the full ZIP comparison.
#[cfg(windows)]
#[derive(Debug)]
struct HeldInstalledEntry {
    path: PathBuf,
    handle: File,
    identity: file_identity::FileIdentity,
    bytes: u64,
    modified: SystemTime,
    is_file: bool,
    direct_members: BTreeMap<OsString, bool>,
}

#[cfg(windows)]
impl HeldInstalledEntry {
    fn open(path: &Path, is_file: bool) -> eyre::Result<Self> {
        let metadata = fs::symlink_metadata(path)?;
        eyre::ensure!(
            !is_reparse_point(&metadata)
                && metadata.file_type().is_file() == is_file
                && (is_file || metadata.file_type().is_dir()),
            "Verified JBRSDK installed path is unsafe: {}",
            path.display()
        );
        let handle = Self::open_guard(path, is_file)?;
        let metadata = handle.metadata()?;
        eyre::ensure!(
            !is_reparse_point(&metadata)
                && metadata.file_type().is_file() == is_file
                && (is_file || metadata.file_type().is_dir()),
            "Verified JBRSDK installed handle is unsafe: {}",
            path.display()
        );
        let entry = Self {
            path: path.to_path_buf(),
            identity: file_identity::file_identity(&handle)?,
            bytes: metadata.len(),
            modified: metadata.modified()?,
            handle,
            is_file,
            direct_members: if is_file {
                BTreeMap::new()
            } else {
                Self::read_direct_members(path)?
            },
        };
        entry.recheck()?;
        Ok(entry)
    }

    fn open_guard(path: &Path, is_file: bool) -> eyre::Result<File> {
        use std::os::windows::fs::OpenOptionsExt as _;
        let mut options = OpenOptions::new();
        if is_file {
            options.read(true).share_mode(1).custom_flags(0x0020_0000);
        } else {
            options
                .access_mode(0x0081)
                .share_mode(1)
                .custom_flags(0x0220_0000);
        }
        Ok(options.open(path)?)
    }

    fn recheck(&self) -> eyre::Result<()> {
        self.recheck_with_metadata(File::metadata)
    }

    fn recheck_with_metadata(
        &self,
        mut metadata_for: impl FnMut(&File) -> io::Result<fs::Metadata>,
    ) -> eyre::Result<()> {
        let metadata = fs::symlink_metadata(&self.path)?;
        let reopened = Self::open_guard(&self.path, self.is_file)?;
        let current = metadata_for(&reopened)?;
        let held = metadata_for(&self.handle)?;
        eyre::ensure!(
            !is_reparse_point(&metadata)
                && metadata.file_type().is_file() == self.is_file
                && (self.is_file || metadata.file_type().is_dir())
                && current.len() == self.bytes
                && held.len() == self.bytes
                && current.modified()? == self.modified
                && held.modified()? == self.modified
                && file_identity::file_identity(&reopened)? == self.identity
                && file_identity::file_identity(&self.handle)? == self.identity,
            "Verified JBRSDK installed path changed: {}",
            self.path.display()
        );
        if !self.is_file {
            eyre::ensure!(
                Self::read_direct_members(&self.path)? == self.direct_members,
                "Verified JBRSDK installed directory membership changed: {}",
                self.path.display()
            );
        }
        Ok(())
    }

    fn read_direct_members(path: &Path) -> eyre::Result<BTreeMap<OsString, bool>> {
        let mut members = BTreeMap::new();
        for (index, entry) in fs::read_dir(path)?.enumerate() {
            eyre::ensure!(
                index < MAX_ZIP_ENTRIES,
                "Verified JBRSDK directory exceeds its direct member budget: {}",
                path.display()
            );
            let entry = entry?;
            let metadata = fs::symlink_metadata(entry.path())?;
            eyre::ensure!(
                !is_reparse_point(&metadata)
                    && (metadata.file_type().is_file() || metadata.file_type().is_dir()),
                "Verified JBRSDK directory contains an unsafe direct member: {}",
                entry.path().display()
            );
            eyre::ensure!(
                members
                    .insert(entry.file_name(), metadata.file_type().is_file())
                    .is_none(),
                "Verified JBRSDK directory repeated a direct member: {}",
                path.display()
            );
        }
        Ok(members)
    }
}

#[cfg(windows)]
#[derive(Debug)]
struct HeldInstalledTree {
    home: PathBuf,
    root: HeldInstalledEntry,
    entries: Vec<HeldInstalledEntry>,
}

#[cfg(windows)]
impl HeldInstalledTree {
    fn capture(home: &Path) -> eyre::Result<Self> {
        let root = HeldInstalledEntry::open(home, false)?;
        let mut entries = Vec::with_capacity(6);
        for (relative, is_file) in [
            (RECEIPT_NAME, true),
            ("bin", false),
            ("bin/java.exe", true),
            ("bin/javac.exe", true),
            ("lib", false),
            ("lib/modules", true),
        ] {
            entries.push(HeldInstalledEntry::open(&home.join(relative), is_file)?);
        }
        let tree = Self {
            home: home.to_path_buf(),
            root,
            entries,
        };
        tree.recheck(home)?;
        Ok(tree)
    }

    fn recheck(&self, home: &Path) -> eyre::Result<()> {
        eyre::ensure!(home == self.home, "Verified JBRSDK installed home changed");
        self.root.recheck()?;
        for entry in &self.entries {
            entry.recheck()?;
        }
        Ok(())
    }
}

/// A pinned SDK image checked against the authenticated ZIP at acquisition.
/// Keep the archive handle alive so a later consumer can recheck the same bytes.
#[derive(Debug)]
pub struct VerifiedPinnedJbrsdk {
    home: PathBuf,
    cache_root: PathBuf,
    pin: JdkPinV4,
    artifact: JdkArtifactV4,
    archive: File,
    archive_path: PathBuf,
    archive_len: u64,
    #[cfg(windows)]
    held_install: HeldInstalledTree,
}

impl VerifiedPinnedJbrsdk {
    #[must_use]
    pub fn home(&self) -> &Path {
        &self.home
    }

    pub(crate) fn archive_path(&self) -> &Path {
        &self.archive_path
    }

    pub(crate) fn selected_home(
        &self,
        cache: &Path,
        pin: &JdkPinV4,
        artifact: &JdkArtifactV4,
    ) -> eyre::Result<&Path> {
        eyre::ensure!(
            cache == self.cache_root
                && pin.major == self.pin.major
                && pin.vendor == self.pin.vendor
                && pin.flavor == self.pin.flavor
                && pin.version == self.pin.version
                && pin.build == self.pin.build
                && artifact == &self.artifact
                && pin.artifacts.contains(artifact),
            "Verified JBRSDK root or lock pin changed"
        );
        Ok(&self.home)
    }

    /// Check that the caller still holds the selected installation and archive.
    pub(crate) fn recheck_for(
        &mut self,
        cache_root: &Path,
        pin: &JdkPinV4,
        artifact: &JdkArtifactV4,
    ) -> eyre::Result<&Path> {
        self.recheck_for_controlled(cache_root, pin, artifact, InstallControl::default())
    }

    /// # Errors
    /// Returns an error if the pinned SDK archive changed or cannot be rechecked.
    pub fn recheck_for_controlled(
        &mut self,
        cache_root: &Path,
        pin: &JdkPinV4,
        artifact: &JdkArtifactV4,
        control: InstallControl<'_>,
    ) -> eyre::Result<&Path> {
        control.checkpoint()?;
        self.selected_home(cache_root, pin, artifact)?;
        for directory in [
            &self.cache_root,
            &self.cache_root.join("archives"),
            &self.cache_root.join("installs"),
            &self.home,
        ] {
            require_existing_safe_cache_dir(directory)?;
        }
        let archive_path = &self.archive_path;
        eyre::ensure!(
            is_real_file(archive_path)
                && file_identity::file_identity(&File::open(archive_path)?)?
                    == file_identity::file_identity(&self.archive)?,
            "Verified JBRSDK archive path changed"
        );
        eyre::ensure!(
            self.archive.metadata()?.len() == self.archive_len,
            "Verified JBRSDK archive length changed"
        );
        #[cfg(windows)]
        self.recheck_held_install()?;
        #[cfg(not(windows))]
        check_installed_receipt(&self.home, artifact, &receipt(pin, artifact))?;
        control.checkpoint()?;
        Ok(&self.home)
    }

    #[cfg(windows)]
    fn recheck_held_install(&self) -> eyre::Result<()> {
        let held_started = Instant::now();
        self.held_install.recheck(&self.home)?;
        tracing::info!(
            phase = "warm_sdk_installed_held_identity",
            elapsed_ms = held_started.elapsed().as_millis(),
            "warm_run_stage"
        );
        Ok(())
    }
}

fn require_existing_safe_cache_dir(path: &Path) -> eyre::Result<()> {
    for component_path in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let metadata = fs::symlink_metadata(component_path)?;
        eyre::ensure!(
            metadata.file_type().is_dir() && !is_reparse_point(&metadata),
            "Verified JBRSDK cache directory is not a real directory: {}",
            component_path.display()
        );
    }
    Ok(())
}

/// Acquire an exact ZIP artifact in a caller-selected cache root. This does not
/// choose a pin, install a runtime into the user's JDK directory, or run Java.
/// # Errors
/// Returns an error if the pinned archive cannot be obtained and checked against its digest.
pub fn acquire_pinned_jbrsdk_zip(
    pin: &JdkPinV4,
    artifact: &JdkArtifactV4,
    cache_root: &Path,
    offline: bool,
) -> eyre::Result<PathBuf> {
    Ok(
        acquire_verified_pinned_jbrsdk_zip(pin, artifact, cache_root, offline)?
            .home()
            .to_path_buf(),
    )
}

/// Retain the authenticated archive handle and exact pin for guarded callers.
pub(crate) fn acquire_verified_pinned_jbrsdk_zip(
    pin: &JdkPinV4,
    artifact: &JdkArtifactV4,
    cache_root: &Path,
    offline: bool,
) -> eyre::Result<VerifiedPinnedJbrsdk> {
    acquire_verified_pinned_jbrsdk_zip_with(pin, artifact, cache_root, offline, fetch_zip_url)
}

/// Same managed installer, with optional operational pacing/cancellation.
/// # Errors
/// Returns an error if the verified archive cannot be extracted and admitted under the cache root.
pub fn install_verified_pinned_jbrsdk(
    pin: &JdkPinV4,
    artifact: &JdkArtifactV4,
    cache_root: &Path,
    offline: bool,
    control: InstallControl<'_>,
) -> eyre::Result<VerifiedPinnedJbrsdk> {
    acquire_with_control(pin, artifact, cache_root, offline, control, fetch_zip_url)
}

#[cfg(test)]
fn acquire_pinned_jbrsdk_zip_with(
    pin: &JdkPinV4,
    artifact: &JdkArtifactV4,
    cache_root: &Path,
    offline: bool,
    fetch: impl FnOnce(&str, &mut File) -> eyre::Result<()>,
) -> eyre::Result<PathBuf> {
    Ok(
        acquire_verified_pinned_jbrsdk_zip_with(pin, artifact, cache_root, offline, fetch)?
            .home()
            .to_path_buf(),
    )
}

fn acquire_verified_pinned_jbrsdk_zip_with(
    pin: &JdkPinV4,
    artifact: &JdkArtifactV4,
    cache_root: &Path,
    offline: bool,
    fetch: impl FnOnce(&str, &mut File) -> eyre::Result<()>,
) -> eyre::Result<VerifiedPinnedJbrsdk> {
    acquire_with_control(
        pin,
        artifact,
        cache_root,
        offline,
        InstallControl::default(),
        fetch,
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "Keep exact archive acquisition, private install verification and completion-seal publication in one transaction."
)]
fn acquire_with_control(
    pin: &JdkPinV4,
    artifact: &JdkArtifactV4,
    cache_root: &Path,
    offline: bool,
    control: InstallControl<'_>,
    fetch: impl FnOnce(&str, &mut File) -> eyre::Result<()>,
) -> eyre::Result<VerifiedPinnedJbrsdk> {
    control.validate(is_linux_tar(artifact))?;
    let paths = JdkCachePaths::new(cache_root, pin, artifact)?;
    let sha = artifact.sha512.to_ascii_lowercase();
    let archive_dir = cache_root.join("archives");
    let install_dir = cache_root.join("installs");
    let lock_dir = cache_root.join("locks");
    ensure_safe_cache_dir(cache_root)?;
    ensure_safe_cache_dir(&archive_dir)?;
    ensure_safe_cache_dir(&install_dir)?;
    ensure_safe_cache_dir(&lock_dir)?;
    let lock_path = &paths.lock;
    let label = format!("JBRSDK {} {}", pin.version, artifact.platform);
    let expected_receipt = receipt(pin, artifact);
    let expected_seal = format!("{SEALED_RECEIPT_SCHEMA}{expected_receipt}");
    // Fast path: reuse an already-sealed immutable JDK installation without
    // taking the exclusive producer lock, so concurrent same-version builds
    // sharing one user cache never serialize on JDK validation.
    if read_seal(&paths.seal, &expected_seal)?
        && let Ok(sdk) = open_sealed_sdk(
            pin,
            artifact,
            cache_root,
            paths.home.clone(),
            &paths.archive,
            &expected_receipt,
        )
    {
        return Ok(sdk);
    }
    let _watchdog = DurationWatchdogGuard::start(
        format!("acquire {label}"),
        expected_duration_for_phase("warm_sdk_acquire_image"),
    );
    let _lock = if let Some(cancel) = control.cancellation {
        ArtifactLock::acquire_with_cancellation(lock_path, label, cancel.clone())?
    } else {
        ArtifactLock::acquire(lock_path, label)?
    };
    control.checkpoint()?;

    paths.adopt(cache_root, pin, artifact)?;
    let archive = paths.archive;
    match fs::symlink_metadata(&archive) {
        Ok(metadata) if metadata.file_type().is_file() && !is_reparse_point(&metadata) => (),
        Ok(_) => {
            eyre::bail!(
                "JBRSDK cache archive is not a regular file: {}",
                archive.display()
            );
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if offline {
                eyre::bail!(
                    "JBRSDK archive {} is not cached and offline mode forbids downloading it",
                    artifact.url
                );
            }
            let mut temporary = tempfile::Builder::new()
                .prefix(".sfm-jbrsdk-archive.")
                .suffix(".tmp")
                .tempfile_in(archive_dir.canonicalize()?)?;
            fetch(&artifact.url, temporary.as_file_mut())?;
            control.checkpoint()?;
            temporary.as_file_mut().flush()?;
            temporary.as_file_mut().sync_all()?;
            verify_archive_sha512(temporary.as_file_mut(), &sha)?;
            match temporary.persist_noclobber(&publish_destination(&archive)?) {
                Ok(_) => (),
                Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => (),
                Err(error) => return Err(error.error).wrap_err("Failed to publish JBRSDK archive"),
            }
        }
        Err(error) => return Err(error).wrap_err("Failed to inspect JBRSDK archive cache"),
    }
    // The same file handle is hashed, parsed, and extracted. Reopening after
    // verification would allow replacement of the path between those steps.
    let installed = paths.home;
    let seal = paths.seal;
    if read_seal(&seal, &expected_seal)? {
        // Our only writer publishes a complete, checked install before this
        // seal. A hit trusts that the user has not edited the managed cache.
        return open_sealed_sdk(
            pin,
            artifact,
            cache_root,
            installed,
            &archive,
            &expected_receipt,
        );
    }
    if is_linux_tar(artifact) {
        return acquire_tar_install(
            pin,
            artifact,
            cache_root,
            &archive,
            &installed,
            &sha,
            &expected_receipt,
            &seal,
            &expected_seal,
            control,
        );
    }
    let archive_started = Instant::now();
    let mut verified_zip = open_verified_archive(&archive, &sha)?;
    tracing::info!(
        phase = "warm_sdk_initial_archive_sha512",
        elapsed_ms = archive_started.elapsed().as_millis(),
        "warm_run_stage"
    );
    match fs::symlink_metadata(&installed) {
        Ok(_) => {
            let install_started = Instant::now();
            verify_installed_home(&installed, artifact, &expected_receipt, &mut verified_zip)?;
            tracing::info!(
                phase = "warm_sdk_initial_installed_compare",
                elapsed_ms = install_started.elapsed().as_millis(),
                "warm_run_stage"
            );
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let stage = tempfile::Builder::new()
                .prefix(".sfm-jbrsdk-install.")
                .tempdir_in(&install_dir)?;
            let payload = stage.path().join("payload");
            fs::create_dir(&payload)?;
            extract_zip_safely(&mut verified_zip, &payload)?;
            let home = locate_jdk_home(&payload, artifact)?;
            write_receipt(&home, &expected_receipt)?;
            verify_installed_home(&home, artifact, &expected_receipt, &mut verified_zip)?;
            rename_directory_with_windows_retry(&home, &publish_destination(&installed)?)
                .wrap_err_with(|| {
                    format!(
                        "Failed to publish JBRSDK installation {}",
                        installed.display()
                    )
                })?;
        }
        Err(error) => return Err(error).wrap_err("Failed to inspect cached JBRSDK installation"),
    }
    #[cfg(windows)]
    let held_install = HeldInstalledTree::capture(&installed)?;
    write_seal(&seal, &expected_seal)?;
    let archive_path = archive;
    let archive = verified_zip.into_inner();
    let archive_len = archive.metadata()?.len();
    Ok(VerifiedPinnedJbrsdk {
        home: installed,
        cache_root: cache_root.to_path_buf(),
        pin: pin.clone(),
        artifact: artifact.clone(),
        archive,
        archive_path,
        archive_len,
        #[cfg(windows)]
        held_install,
    })
}

fn is_linux_tar(artifact: &JdkArtifactV4) -> bool {
    artifact.platform.starts_with("linux-") && artifact.url.ends_with(".tar.gz")
}

/// On Windows, freshly unpacked executables/DLLs are briefly scanned by antivirus,
/// causing directory `fs::rename` to fail transiently with `ERROR_SHARING_VIOLATION` (32)
/// or `ERROR_ACCESS_DENIED` (5). Retry briefly with backoff before giving up.
fn rename_directory_with_windows_retry(from: &Path, to: &Path) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut attempt = 0_u32;
    loop {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(error)
                if cfg!(windows)
                    && matches!(error.raw_os_error(), Some(5 | 32))
                    && Instant::now() < deadline =>
            {
                attempt += 1;
                let delay =
                    Duration::from_millis(100_u64.saturating_mul(u64::from(attempt)).min(500));
                if attempt == 1 || attempt.is_multiple_of(5) {
                    tracing::warn!(
                        from = %from.display(),
                        to = %to.display(),
                        attempt,
                        os_error = ?error.raw_os_error(),
                        "Transient Windows sharing violation publishing JBRSDK directory; retrying"
                    );
                }
                thread::sleep(delay);
            }
            Err(error) => return Err(error),
        }
    }
}

fn archive_name(slot: &str, artifact: &JdkArtifactV4) -> String {
    let extension = if is_linux_tar(artifact) {
        "tar.gz"
    } else {
        "zip"
    };
    format!("{slot}.{extension}")
}

fn verify_archive_identity(pin: &JdkPinV4, artifact: &JdkArtifactV4) -> eyre::Result<()> {
    if is_linux_tar(artifact) {
        eyre::ensure!(
            cfg!(target_os = "linux"),
            "Linux JBRSDK tarballs require a Linux host"
        );
        let mut zip_identity = artifact.clone();
        zip_identity.url = artifact
            .url
            .strip_suffix(".tar.gz")
            .ok_or_else(|| eyre::eyre!("Linux JBRSDK archive URL has no .tar.gz suffix"))?
            .to_owned()
            + ".zip";
        return verify_zip_identity(pin, &zip_identity);
    }
    verify_zip_identity(pin, artifact)
}

#[expect(
    clippy::too_many_arguments,
    reason = "uses the already-locked cache paths and exact receipt"
)]
fn acquire_tar_install(
    pin: &JdkPinV4,
    artifact: &JdkArtifactV4,
    cache_root: &Path,
    archive_path: &Path,
    installed: &Path,
    sha: &str,
    expected_receipt: &str,
    seal: &Path,
    expected_seal: &str,
    control: InstallControl<'_>,
) -> eyre::Result<VerifiedPinnedJbrsdk> {
    control.checkpoint()?;
    let mut archive = open_held_archive(archive_path)?;
    let sealed = read_seal(seal, expected_seal)?;
    match fs::symlink_metadata(installed) {
        Ok(_) => {
            check_installed_receipt(installed, artifact, expected_receipt)?;
            linux_tar::process(&mut archive, TarOperation::Verify, installed, sha, control)?;
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound && !sealed => {
            let stage =
                tempfile::Builder::new()
                    .prefix(".sfm-jbrsdk-install.")
                    .tempdir_in(installed.parent().ok_or_else(|| {
                        eyre::eyre!("JBRSDK installation has no parent directory")
                    })?)?;
            let payload = stage.path().join("payload");
            fs::create_dir(&payload)?;
            linux_tar::process(&mut archive, TarOperation::Extract, &payload, sha, control)?;
            control.checkpoint()?;
            write_receipt(&payload, expected_receipt)?;
            check_installed_receipt(&payload, artifact, expected_receipt)?;
            control.checkpoint()?;
            rename_directory_with_windows_retry(&payload, &publish_destination(installed)?)?;
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            eyre::bail!("JBRSDK completion seal exists without its installation");
        }
        Err(error) => return Err(error).wrap_err("Failed to inspect cached JBRSDK installation"),
    }
    if !sealed {
        control.checkpoint()?;
        write_seal(seal, expected_seal)?;
    }
    let archive_len = archive.metadata()?.len();
    Ok(VerifiedPinnedJbrsdk {
        home: installed.to_path_buf(),
        cache_root: cache_root.to_path_buf(),
        pin: pin.clone(),
        artifact: artifact.clone(),
        archive,
        archive_path: archive_path.to_owned(),
        archive_len,
        #[cfg(windows)]
        held_install: HeldInstalledTree::capture(installed)?,
    })
}

fn verify_zip_identity(pin: &JdkPinV4, artifact: &JdkArtifactV4) -> eyre::Result<()> {
    if artifact.url.ends_with(".tar.gz") {
        eyre::bail!(
            "JBRSDK tar.gz acquisition is not supported by this ZIP-only cache; an exact ZIP artifact and checksum must be pinned separately"
        );
    }
    let version_parts = pin.version.split('.').collect::<Vec<_>>();
    let build_parts = pin
        .build
        .strip_prefix('b')
        .and_then(|value| value.split_once('.'));
    if pin.major == 0
        || version_parts.len() < 3
        || version_parts
            .iter()
            .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
        || version_parts[0].parse::<u32>().ok() != Some(pin.major)
        || !build_parts.is_some_and(|(family, revision)| {
            !family.is_empty()
                && !revision.is_empty()
                && family.bytes().all(|byte| byte.is_ascii_digit())
                && revision.bytes().all(|byte| byte.is_ascii_digit())
        })
        || pin.vendor != "JetBrains"
        || pin.flavor != "jbrsdk"
        || artifact.platform.is_empty()
        || !artifact
            .platform
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        eyre::bail!("Invalid exact JBRSDK ZIP identity");
    }
    let expected_url = format!(
        "https://cache-redirector.jetbrains.com/intellij-jbr/jbrsdk-{}-{}-{}.zip",
        pin.version, artifact.platform, pin.build
    );
    if artifact.url != expected_url {
        eyre::bail!("JBRSDK ZIP URL does not match the exact pinned SDK identity");
    }
    if artifact.sha512.len() != 128 || !artifact.sha512.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        eyre::bail!("JBRSDK ZIP needs a 128-character SHA-512 digest");
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn open_existing_pinned_jbrsdk(
    pin: &JdkPinV4,
    artifact: &JdkArtifactV4,
    cache_root: &Path,
) -> eyre::Result<VerifiedPinnedJbrsdk> {
    let paths = JdkCachePaths::existing(cache_root, pin, artifact)?;
    check_cache_dir(&cache_root.join("archives"), false)?;
    check_cache_dir(&cache_root.join("installs"), false)?;
    let expected_receipt = receipt(pin, artifact);
    eyre::ensure!(
        read_seal(
            &paths.seal,
            &format!("{SEALED_RECEIPT_SCHEMA}{expected_receipt}")
        )?,
        "Missing installed JBRSDK {} for {}",
        pin.version,
        artifact.platform
    );
    open_sealed_sdk(
        pin,
        artifact,
        cache_root,
        paths.home,
        &paths.archive,
        &expected_receipt,
    )
}

fn open_sealed_sdk(
    pin: &JdkPinV4,
    artifact: &JdkArtifactV4,
    cache_root: &Path,
    home: PathBuf,
    archive: &Path,
    expected_receipt: &str,
) -> eyre::Result<VerifiedPinnedJbrsdk> {
    check_installed_receipt(&home, artifact, expected_receipt)?;
    let archive_path = archive.to_owned();
    let archive = open_held_archive(archive)?;
    let archive_len = archive.metadata()?.len();
    #[cfg(windows)]
    let held_install = HeldInstalledTree::capture(&home)?;
    tracing::info!(phase = "warm_sdk_sealed_reuse", "warm_run_stage");
    Ok(VerifiedPinnedJbrsdk {
        home,
        cache_root: cache_root.to_path_buf(),
        pin: pin.clone(),
        artifact: artifact.clone(),
        archive,
        archive_path,
        archive_len,
        #[cfg(windows)]
        held_install,
    })
}

fn ensure_safe_cache_dir(path: &Path) -> eyre::Result<()> {
    check_cache_dir(path, true)
}

fn check_cache_dir(path: &Path, create: bool) -> eyre::Result<()> {
    if !path.is_absolute() {
        eyre::bail!("JBRSDK cache path must be absolute: {}", path.display());
    }
    for component_path in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        match fs::symlink_metadata(component_path) {
            Ok(metadata) => {
                if !metadata.file_type().is_dir() || is_reparse_point(&metadata) {
                    eyre::bail!(
                        "JBRSDK cache directory is not a real directory: {}",
                        component_path.display()
                    );
                }
            }
            Err(error) if create && error.kind() == io::ErrorKind::NotFound => {
                fs::create_dir(component_path).wrap_err_with(|| {
                    format!(
                        "Failed to create JBRSDK cache directory {}",
                        component_path.display()
                    )
                })?;
            }
            Err(error) => {
                return Err(error).wrap_err_with(|| {
                    format!(
                        "Failed to inspect JBRSDK cache directory {}",
                        component_path.display()
                    )
                });
            }
        }
    }
    Ok(())
}

fn is_reparse_point(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn fetch_zip_url(url: &str, destination: &mut File) -> eyre::Result<()> {
    let client = blocking::Client::builder()
        .user_agent(concat!("sfm-propagate-changes/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(30))
        .timeout(Duration::from_mins(30))
        .build()?;
    let mut response = client.get(url).send()?.error_for_status()?;
    let mut buffer = vec![0_u8; 128 * 1024].into_boxed_slice();
    let mut size = 0_u64;
    loop {
        let read = response.read(&mut buffer)?;
        if read == 0 {
            return Ok(());
        }
        size = size
            .checked_add(read as u64)
            .ok_or_else(|| eyre::eyre!("JBRSDK archive is too large"))?;
        if size > MAX_ARCHIVE_BYTES {
            eyre::bail!("JBRSDK archive exceeds the 2 GiB download limit");
        }
        destination.write_all(&buffer[..read])?;
    }
}

fn open_held_archive(path: &Path) -> eyre::Result<File> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_file()
        || is_reparse_point(&metadata)
        || metadata.len() > MAX_ARCHIVE_BYTES
    {
        eyre::bail!(
            "JBRSDK archive is not a regular bounded file: {}",
            path.display()
        );
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0x1) // FILE_SHARE_READ
    };
    let file = options.open(path)?;
    eyre::ensure!(
        file.metadata()?.len() == metadata.len(),
        "JBRSDK archive changed while opening"
    );
    Ok(file)
}

fn open_verified_archive(path: &Path, expected: &str) -> eyre::Result<ZipArchive<File>> {
    let mut file = open_held_archive(path)?;
    verify_archive_sha512(&mut file, expected)
        .map_err(|error| eyre::eyre!("Failed to verify JBRSDK ZIP {}: {error}", path.display()))?;
    file.rewind()?;
    Ok(ZipArchive::new(file)?)
}

fn verify_archive_sha512(file: &mut File, expected: &str) -> eyre::Result<()> {
    let metadata = file.metadata()?;
    if !metadata.file_type().is_file() || metadata.len() > MAX_ARCHIVE_BYTES {
        eyre::bail!("JBRSDK archive is not a regular file within the download limit");
    }
    file.rewind()?;
    let mut digest = Sha512::new();
    let mut buffer = vec![0_u8; 128 * 1024].into_boxed_slice();
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
    }
    if format!("{:x}", digest.finalize()) != expected {
        eyre::bail!("JBRSDK archive SHA-512 mismatch");
    }
    Ok(())
}

fn extract_zip_safely(zip: &mut ZipArchive<File>, destination: &Path) -> eyre::Result<()> {
    if zip.len() > MAX_ZIP_ENTRIES {
        eyre::bail!("JBRSDK ZIP has too many entries");
    }
    let mut seen = BTreeSet::new();
    let mut extracted_bytes = 0_u64;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let (relative, key) = safe_zip_name(entry.name())?;
        if entry.enclosed_name().is_none() || !seen.insert(key) {
            eyre::bail!(
                "JBRSDK ZIP has an unsafe or duplicate path: {}",
                entry.name()
            );
        }
        if entry.is_symlink()
            || entry.unix_mode().is_some_and(|mode| {
                let kind = mode & 0o170_000;
                kind != 0 && kind != if entry.is_dir() { 0o040_000 } else { 0o100_000 }
            })
        {
            eyre::bail!("JBRSDK ZIP contains a non-file entry: {}", entry.name());
        }
        let output = destination.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&output)?;
            continue;
        }
        let remaining = MAX_EXTRACTED_BYTES.saturating_sub(extracted_bytes);
        if entry.size() > remaining {
            eyre::bail!("JBRSDK ZIP exceeds the 8 GiB extraction limit");
        }
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&output)?;
        let copied = io::copy(&mut (&mut entry).take(remaining + 1), &mut file)?;
        if copied != entry.size() {
            eyre::bail!("JBRSDK ZIP entry has an invalid size: {}", entry.name());
        }
        extracted_bytes += copied;
        file.sync_all()?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let permissions = mode & 0o777;
            if permissions != 0 {
                fs::set_permissions(&output, fs::Permissions::from_mode(permissions))?;
            }
        }
    }
    Ok(())
}

fn safe_zip_name(name: &str) -> eyre::Result<(PathBuf, String)> {
    let name = name.strip_suffix('/').unwrap_or(name);
    if name.is_empty() || name.len() > 4096 || name.contains('\\') {
        eyre::bail!("Unsafe JBRSDK ZIP path: {name}");
    }
    let mut path = PathBuf::new();
    let mut normalized = Vec::new();
    for component in name.split('/') {
        let stem = component.split('.').next().unwrap_or_default();
        let upper = stem.to_ascii_uppercase();
        let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (upper.len() == 4
                && (upper.starts_with("COM") || upper.starts_with("LPT"))
                && upper.as_bytes()[3].is_ascii_digit()
                && upper.as_bytes()[3] != b'0');
        if component.is_empty()
            || component == "."
            || component == ".."
            || component.ends_with([' ', '.'])
            || component
                .chars()
                .any(|ch| ch <= '\u{1f}' || "<>:\"|?*".contains(ch))
            || reserved
        {
            eyre::bail!("Unsafe JBRSDK ZIP path: {name}");
        }
        path.push(component);
        normalized.push(component.to_lowercase());
    }
    Ok((path, normalized.join("/")))
}

fn locate_jdk_home(payload: &Path, artifact: &JdkArtifactV4) -> eyre::Result<PathBuf> {
    if has_jdk_executables(payload, artifact) {
        return Ok(payload.to_path_buf());
    }
    let children = fs::read_dir(payload)?.collect::<Result<Vec<_>, _>>()?;
    if children.len() == 1 && children[0].file_type()?.is_dir() {
        let home = children[0].path();
        if has_jdk_executables(&home, artifact) {
            return Ok(home);
        }
    }
    eyre::bail!("JBRSDK ZIP does not contain a single SDK home with java and javac");
}

fn has_jdk_executables(home: &Path, artifact: &JdkArtifactV4) -> bool {
    let suffix = if artifact.platform.starts_with("windows-") {
        ".exe"
    } else {
        ""
    };
    is_real_dir(&home.join("bin"))
        && is_real_file(&home.join("bin").join(format!("java{suffix}")))
        && is_real_file(&home.join("bin").join(format!("javac{suffix}")))
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.file_type().is_dir() && !is_reparse_point(&metadata))
}

fn is_real_file(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.file_type().is_file() && !is_reparse_point(&metadata))
}

fn receipt(pin: &JdkPinV4, artifact: &JdkArtifactV4) -> String {
    format!(
        "sfm-jbrsdk-cache-v1\nmajor={}\nvendor={}\nversion={}\nbuild={}\nflavor={}\nplatform={}\nurl={}\nsha512={}\n",
        pin.major,
        pin.vendor,
        pin.version,
        pin.build,
        pin.flavor,
        artifact.platform,
        artifact.url,
        artifact.sha512.to_ascii_lowercase()
    )
}

fn write_receipt(home: &Path, expected: &str) -> eyre::Result<()> {
    let path = home.join(RECEIPT_NAME);
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(expected.as_bytes())?;
    file.sync_all()?;
    Ok(())
}

/// Windows publication APIs need a verbatim destination for long, checked cache
/// roots. Resolve only the existing parent; the final leaf must remain absent.
fn publish_destination(path: &Path) -> eyre::Result<PathBuf> {
    #[cfg(windows)]
    {
        let parent = path
            .parent()
            .ok_or_else(|| eyre::eyre!("JBRSDK publication has no parent"))?;
        let leaf = path
            .file_name()
            .ok_or_else(|| eyre::eyre!("JBRSDK publication has no leaf"))?;
        Ok(fs::canonicalize(parent)?.join(leaf))
    }
    #[cfg(not(windows))]
    {
        Ok(path.to_path_buf())
    }
}

fn read_seal(path: &Path, expected: &str) -> eyre::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            eyre::ensure!(
                metadata.file_type().is_file() && !is_reparse_point(&metadata),
                "JBRSDK completion seal is unsafe"
            );
            eyre::ensure!(
                fs::read_to_string(path)? == expected,
                "JBRSDK completion seal differs from the selected pin"
            );
            Ok(true)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn write_seal(path: &Path, expected: &str) -> eyre::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| eyre::eyre!("JBRSDK seal has no parent"))?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".sfm-jbrsdk-seal.")
        .tempfile_in(parent.canonicalize()?)?;
    temporary.write_all(expected.as_bytes())?;
    temporary.as_file_mut().sync_all()?;
    match temporary.persist_noclobber(&publish_destination(path)?) {
        Ok(_) => Ok(()),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
            eyre::ensure!(read_seal(path, expected)?, "JBRSDK completion seal missing");
            Ok(())
        }
        Err(error) => Err(error.error.into()),
    }
}

fn check_installed_receipt(
    home: &Path,
    artifact: &JdkArtifactV4,
    expected: &str,
) -> eyre::Result<()> {
    eyre::ensure!(
        is_real_dir(home)
            && has_jdk_executables(home, artifact)
            && is_real_file(&home.join("lib/modules")),
        "Cached JBRSDK installation is incomplete or unsafe: {}",
        home.display()
    );
    let path = home.join(RECEIPT_NAME);
    eyre::ensure!(
        is_real_file(&path) && fs::read_to_string(path)? == expected,
        "Cached JBRSDK installation has no matching checksum receipt: {}",
        home.display()
    );
    Ok(())
}

/// Full cache integrity audit. Normal sealed reuse deliberately does not call this.
/// # Errors
/// Returns an error if the SDK archive or its lock metadata cannot be inspected.
pub fn audit_pinned_jbrsdk_zip(
    pin: &JdkPinV4,
    artifact: &JdkArtifactV4,
    cache_root: &Path,
) -> eyre::Result<()> {
    let paths = JdkCachePaths::existing(cache_root, pin, artifact)?;
    let sha = artifact.sha512.to_ascii_lowercase();
    for directory in [
        cache_root.to_path_buf(),
        cache_root.join("archives"),
        cache_root.join("installs"),
        cache_root.join("locks"),
    ] {
        require_existing_safe_cache_dir(&directory)?;
    }
    let _lock = ArtifactLock::acquire(
        &paths.lock,
        format!("JBRSDK audit {} {}", pin.version, artifact.platform),
    )?;
    let archive = paths.archive;
    let home = paths.home;
    if is_linux_tar(artifact) {
        let mut archive = open_held_archive(&archive)?;
        require_existing_safe_cache_dir(&home)?;
        check_installed_receipt(&home, artifact, &receipt(pin, artifact))?;
        return linux_tar::process(
            &mut archive,
            TarOperation::Verify,
            &home,
            &sha,
            InstallControl::default(),
        );
    }
    let mut zip = open_verified_archive(&archive, &sha)?;
    require_existing_safe_cache_dir(&home)?;
    verify_installed_home(&home, artifact, &receipt(pin, artifact), &mut zip)
}

fn verify_installed_home(
    home: &Path,
    artifact: &JdkArtifactV4,
    expected: &str,
    zip: &mut ZipArchive<File>,
) -> eyre::Result<()> {
    if !is_real_dir(home) || !has_jdk_executables(home, artifact) {
        eyre::bail!(
            "Cached JBRSDK installation is incomplete or unsafe: {}",
            home.display()
        );
    }
    let receipt_path = home.join(RECEIPT_NAME);
    if !is_real_file(&receipt_path) || fs::read_to_string(&receipt_path)? != expected {
        eyre::bail!(
            "Cached JBRSDK installation has no matching checksum receipt: {}",
            home.display()
        );
    }
    verify_install_matches_zip(home, artifact, zip)?;
    Ok(())
}

/// The receipt binds an installation to a pin, but it cannot authenticate the
/// installed files: both live in the writable cache. Compare every file to the
/// ZIP that was SHA-512 verified on the same open handle instead.
fn verify_install_matches_zip(
    home: &Path,
    artifact: &JdkArtifactV4,
    zip: &mut ZipArchive<File>,
) -> eyre::Result<()> {
    let prefix = archive_home_prefix(zip, artifact)?;
    let mut expected = BTreeMap::<PathBuf, bool>::new();
    expected.insert(PathBuf::from(RECEIPT_NAME), true);
    let mut extracted_bytes = 0_u64;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let (archived_path, _) = safe_zip_name(entry.name())?;
        let relative = archived_path.strip_prefix(&prefix).wrap_err_with(|| {
            format!(
                "JBRSDK ZIP has content outside its SDK home: {}",
                entry.name()
            )
        })?;
        if relative.as_os_str().is_empty() {
            if !entry.is_dir() {
                eyre::bail!("JBRSDK ZIP SDK home is not a directory");
            }
            continue;
        }
        if entry.enclosed_name().is_none() || entry.is_symlink() {
            eyre::bail!("JBRSDK ZIP has an unsafe entry: {}", entry.name());
        }
        record_expected_path(&mut expected, relative, !entry.is_dir())?;
        if entry.is_dir() {
            continue;
        }
        extracted_bytes = extracted_bytes
            .checked_add(entry.size())
            .filter(|size| *size <= MAX_EXTRACTED_BYTES)
            .ok_or_else(|| eyre::eyre!("JBRSDK ZIP exceeds the 8 GiB extraction limit"))?;
        compare_installed_file(&mut entry, &home.join(relative))?;
    }
    let actual = installed_paths(home, expected.len())?;
    if actual != expected {
        eyre::bail!(
            "Cached JBRSDK installation does not match verified ZIP: {}",
            home.display()
        );
    }
    Ok(())
}

fn archive_home_prefix(
    zip: &mut ZipArchive<File>,
    artifact: &JdkArtifactV4,
) -> eyre::Result<PathBuf> {
    let java_name = if artifact.platform.starts_with("windows-") {
        "java.exe"
    } else {
        "java"
    };
    let mut prefix = None;
    for index in 0..zip.len() {
        let entry = zip.by_index(index)?;
        if entry.is_dir() {
            continue;
        }
        let (path, _) = safe_zip_name(entry.name())?;
        if path.file_name().is_some_and(|name| name == java_name)
            && path
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|name| name == "bin")
        {
            let candidate = path
                .parent()
                .and_then(Path::parent)
                .unwrap_or_else(|| Path::new(""));
            if prefix.replace(candidate.to_path_buf()).is_some() {
                eyre::bail!("JBRSDK ZIP contains more than one SDK home");
            }
        }
    }
    prefix.ok_or_else(|| eyre::eyre!("JBRSDK ZIP has no SDK home"))
}

fn record_expected_path(
    expected: &mut BTreeMap<PathBuf, bool>,
    relative: &Path,
    file: bool,
) -> eyre::Result<()> {
    match expected.get(relative) {
        Some(false) if !file => (), // An implicit parent may precede a ZIP directory entry.
        Some(_) => {
            eyre::bail!("JBRSDK ZIP contains a duplicate installed path");
        }
        None => {
            expected.insert(relative.to_path_buf(), file);
        }
    }
    let mut parent = relative.parent();
    while let Some(path) = parent {
        if path.as_os_str().is_empty() {
            break;
        }
        if expected.insert(path.to_path_buf(), false) == Some(true) {
            eyre::bail!("JBRSDK ZIP contains a file/directory collision");
        }
        parent = path.parent();
    }
    Ok(())
}

fn compare_installed_file(entry: &mut ZipFile<'_>, path: &Path) -> eyre::Result<()> {
    let mismatch = || {
        format!(
            "Cached JBRSDK installation does not match verified ZIP: {}",
            path.display()
        )
    };
    let metadata = fs::symlink_metadata(path).wrap_err_with(mismatch)?;
    if !metadata.file_type().is_file()
        || is_reparse_point(&metadata)
        || metadata.len() != entry.size()
    {
        eyre::bail!("{}", mismatch());
    }
    let mut file = File::open(path).wrap_err_with(mismatch)?;
    let mut archived = vec![0_u8; 128 * 1024].into_boxed_slice();
    let mut installed = vec![0_u8; 128 * 1024].into_boxed_slice();
    let mut remaining = entry.size();
    while remaining > 0 {
        let len = usize::try_from(remaining)
            .unwrap_or(archived.len())
            .min(archived.len());
        entry
            .read_exact(&mut archived[..len])
            .wrap_err_with(mismatch)?;
        file.read_exact(&mut installed[..len])
            .wrap_err_with(mismatch)?;
        if archived[..len] != installed[..len] {
            eyre::bail!("{}", mismatch());
        }
        remaining -= len as u64;
    }
    let mut one = [0_u8; 1];
    if entry.read(&mut one).wrap_err_with(mismatch)? != 0
        || file.read(&mut one).wrap_err_with(mismatch)? != 0
    {
        eyre::bail!("{}", mismatch());
    }
    Ok(())
}

fn installed_paths(home: &Path, maximum: usize) -> eyre::Result<BTreeMap<PathBuf, bool>> {
    let mut paths = BTreeMap::new();
    let mut pending = vec![home.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for child in fs::read_dir(&directory)? {
            let child = child?;
            let path = child.path();
            let metadata = fs::symlink_metadata(&path)?;
            if is_reparse_point(&metadata)
                || !(metadata.file_type().is_file() || metadata.file_type().is_dir())
            {
                eyre::bail!(
                    "Cached JBRSDK installation contains an unsafe path: {}",
                    path.display()
                );
            }
            let relative = path.strip_prefix(home)?.to_path_buf();
            paths.insert(relative, metadata.file_type().is_file());
            if paths.len() > maximum {
                eyre::bail!("Cached JBRSDK installation has unexpected extra paths");
            }
            if metadata.file_type().is_dir() {
                pending.push(path);
            }
        }
    }
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jar_build::MinecraftToolchainEnvironment;
    use crate::jdk::JdkSource;
    use crate::jdk::resolve_java_for_lockfile;
    use crate::jdk::select_jdk_source;
    use std::env;
    use std::io::Cursor;
    use std::slice;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    #[test]
    fn sdk_slot_uses_selected_version_build_and_platform() {
        let root = Path::new("cache");
        let pin = pin_for(b"one");
        let expected = fixture_paths(root, &pin);
        let same_coordinates = pin_for(b"different pin");
        assert_eq!(fixture_paths(root, &same_coordinates).home, expected.home);
        assert_eq!(
            expected.home.file_name().unwrap(),
            "JetBrains-jbrsdk-17.0.14-windows-x64-b1367.22"
        );
        let mut changed = pin.clone();
        changed.build = "b1367.23".into();
        changed.artifacts[0].url = changed.artifacts[0].url.replace("1367.22", "1367.23");
        assert_ne!(fixture_paths(root, &changed).home, expected.home);
        changed.artifacts[0].platform = "windows-aarch64".into();
        changed.artifacts[0].url = changed.artifacts[0]
            .url
            .replace("windows-x64", "windows-aarch64");
        assert_ne!(fixture_paths(root, &changed).archive, expected.archive);
    }

    pub(super) fn fixture_paths(root: &Path, pin: &JdkPinV4) -> JdkCachePaths {
        JdkCachePaths::new(root, pin, &pin.artifacts[0]).unwrap()
    }

    fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, contents) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(contents).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn sdk_zip() -> Vec<u8> {
        zip_bytes(&[
            ("sdk/bin/java.exe", b"java"),
            ("sdk/bin/javac.exe", b"javac"),
            ("sdk/lib/modules", b"runtime modules"),
        ])
    }

    #[cfg(windows)]
    #[test]
    fn check_existing_sdk_leaves_an_archive_only_cache_as_is() -> eyre::Result<()> {
        let root = tempfile::tempdir()?;
        let cache = root.path().join("sdk");
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let artifact = &pin.artifacts[0];
        drop(open_existing_pinned_jbrsdk(&pin, artifact, &cache).unwrap_err());
        assert!(!cache.exists());
        fs::create_dir_all(cache.join("archives"))?;
        fs::create_dir(cache.join("installs"))?;
        fs::write(
            cache
                .join("archives")
                .join(archive_name(&artifact.sha512, artifact)),
            bytes,
        )?;
        drop(open_existing_pinned_jbrsdk(&pin, artifact, &cache).unwrap_err());
        assert_eq!(fs::read_dir(cache.join("installs"))?.count(), 0);
        assert!(!cache.join("locks").exists());
        Ok(())
    }

    pub(super) fn pin_for(bytes: &[u8]) -> JdkPinV4 {
        JdkPinV4 {
            major: 17,
            vendor: "JetBrains".to_owned(),
            version: "17.0.14".to_owned(),
            build: "b1367.22".to_owned(),
            flavor: "jbrsdk".to_owned(),
            artifacts: vec![JdkArtifactV4 {
                platform: "windows-x64".to_owned(),
                url: "https://cache-redirector.jetbrains.com/intellij-jbr/jbrsdk-17.0.14-windows-x64-b1367.22.zip".to_owned(),
                sha512: format!("{:x}", Sha512::digest(bytes)),
            }],
        }
    }

    #[cfg(target_os = "linux")]
    pub(super) fn sdk_tar() -> Vec<u8> {
        super::linux_tar::fixture(true)
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_tar_is_verified_installed_rechecked_and_audited() {
        use std::os::unix::fs::PermissionsExt as _;
        let bytes = sdk_tar();
        let mut pin = pin_for(&bytes);
        pin.artifacts[0].platform = "linux-x64".to_owned();
        pin.artifacts[0].url = pin.artifacts[0]
            .url
            .replace("windows-x64", "linux-x64")
            .replace(".zip", ".tar.gz");
        let root = tempfile::tempdir().unwrap();
        let mut image = acquire_verified_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            false,
            |_, file| {
                file.write_all(&bytes)?;
                Ok(())
            },
        )
        .unwrap();
        let home = image.home().to_path_buf();
        assert_eq!(
            fs::metadata(home.join("bin/java"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o755
        );
        assert_eq!(
            fs::read_link(home.join("legal/LICENSE")).unwrap(),
            PathBuf::from("../lib/LICENSE")
        );
        image
            .recheck_for(root.path(), &pin, &pin.artifacts[0])
            .unwrap();
        audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).unwrap();
        let alias_parent = tempfile::tempdir().unwrap();
        let alias = alias_parent.path().join("linked-cache");
        std::os::unix::fs::symlink(root.path(), &alias).unwrap();
        assert!(audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], &alias).is_err());
        drop(image);
        let mut image = acquire_verified_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            true,
            |_, _| panic!("offline tar reuse must not fetch"),
        )
        .unwrap();
        assert_eq!(image.home(), home);
        fs::write(home.join("bin/java"), b"tampered").unwrap();
        image
            .recheck_for(root.path(), &pin, &pin.artifacts[0])
            .unwrap();
        assert!(audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_tar_wrong_download_hash_cannot_publish_an_install() {
        let bytes = sdk_tar();
        let mut pin = pin_for(&bytes);
        pin.artifacts[0].platform = "linux-x64".to_owned();
        pin.artifacts[0].url = pin.artifacts[0]
            .url
            .replace("windows-x64", "linux-x64")
            .replace(".zip", ".tar.gz");
        let root = tempfile::tempdir().unwrap();
        assert!(
            acquire_pinned_jbrsdk_zip_with(
                &pin,
                &pin.artifacts[0],
                root.path(),
                false,
                |_, file| {
                    file.write_all(b"wrong")?;
                    Ok(())
                }
            )
            .is_err()
        );
        assert!(!fixture_paths(root.path(), &pin).home.exists());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn malformed_but_hash_matching_tar_cannot_publish_or_seal() {
        let bytes = b"not a valid gzip archive";
        let mut pin = pin_for(bytes);
        pin.artifacts[0].platform = "linux-x64".to_owned();
        pin.artifacts[0].url = pin.artifacts[0]
            .url
            .replace("windows-x64", "linux-x64")
            .replace(".zip", ".tar.gz");
        let root = tempfile::tempdir().unwrap();
        assert!(
            acquire_pinned_jbrsdk_zip_with(
                &pin,
                &pin.artifacts[0],
                root.path(),
                false,
                |_, file| {
                    file.write_all(bytes)?;
                    Ok(())
                }
            )
            .is_err()
        );
        assert!(!fixture_paths(root.path(), &pin).home.exists());
        assert!(!fixture_paths(root.path(), &pin).seal.exists());
    }

    #[test]
    fn sealed_legacy_install_is_adopted_offline_and_live_paths_remain_usable() -> eyre::Result<()> {
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let artifact = &pin.artifacts[0];
        let root = tempfile::tempdir()?;
        let cache = root.path();
        let named = fixture_paths(cache, &pin);
        let old = JdkCachePaths::legacy(cache, artifact);
        let image =
            acquire_verified_pinned_jbrsdk_zip_with(&pin, artifact, cache, false, |_, stream| {
                stream.write_all(&bytes)?;
                Ok(())
            })?;
        drop(image);
        fs::rename(&named.archive, &old.archive)?;
        fs::rename(&named.home, &old.home)?;
        fs::rename(&named.seal, &old.seal)?;
        assert_eq!(
            JdkCachePaths::existing(cache, &pin, artifact)?.home,
            old.home
        );
        let live_java = File::open(old.home.join("bin/java.exe"))?;
        let migrated =
            acquire_verified_pinned_jbrsdk_zip_with(&pin, artifact, cache, true, |_, _| {
                panic!("legacy SDK must be reused offline")
            })?;
        assert_eq!(migrated.home(), named.home);
        assert_eq!(
            file_identity::file_identity(&live_java)?,
            file_identity::file_identity(&File::open(named.home.join("bin/java.exe"))?)?
        );
        assert_eq!(
            file_identity::file_identity(&File::open(&old.archive)?)?,
            file_identity::file_identity(&File::open(&named.archive)?)?
        );
        assert!(old.home.join("bin/java.exe").is_file());
        drop(migrated);
        audit_pinned_jbrsdk_zip(&pin, artifact, cache)?;
        Ok(())
    }

    #[test]
    fn verified_pinned_image_rechecks_exact_archive_and_install() {
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let root = tempfile::tempdir().unwrap();
        let mut image = acquire_verified_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            false,
            |_, file| {
                file.write_all(&bytes)?;
                Ok(())
            },
        )
        .unwrap();
        assert!(image.home().join("bin/java.exe").is_file());
        let expected_home = image.home().to_path_buf();
        assert_eq!(
            image
                .recheck_for(root.path(), &pin, &pin.artifacts[0])
                .unwrap(),
            expected_home.as_path()
        );
    }

    #[cfg(windows)]
    #[test]
    fn long_cache_root_publishes_archive_install_and_seal() {
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("x".repeat(201));
        fs::create_dir(&root).unwrap();
        let archive = fixture_paths(&root, &pin).archive;
        assert!(archive.to_string_lossy().len() > 260);
        let image = acquire_verified_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            &root,
            false,
            |_, file| {
                file.write_all(&bytes)?;
                Ok(())
            },
        )
        .unwrap();
        assert!(archive.is_file());
        assert!(image.home().join("bin/java.exe").is_file());
        assert!(fixture_paths(&root, &pin).seal.is_file());
        drop(image);
        let reused = acquire_verified_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            &root,
            true,
            |_, _| unreachable!("sealed hit must not fetch"),
        )
        .unwrap();
        drop(reused);
    }

    #[cfg(windows)]
    #[test]
    fn held_verified_archive_blocks_writes_and_replacement_until_drop() {
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let root = tempfile::tempdir().unwrap();
        let archive = fixture_paths(root.path(), &pin).archive;
        let mut image = acquire_verified_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            false,
            |_, file| {
                file.write_all(&bytes)?;
                Ok(())
            },
        )
        .unwrap();
        assert!(fs::write(&archive, b"changed").is_err());
        assert!(fs::rename(&archive, root.path().join("replacement.zip")).is_err());
        image
            .recheck_for(root.path(), &pin, &pin.artifacts[0])
            .unwrap();
        drop(image);
        fs::write(&archive, b"changed").unwrap();
        // The sealed hit deliberately trusts tool-owned bytes between runs.
        let reused = acquire_verified_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            true,
            |_, _| unreachable!("sealed cache hit must not fetch"),
        )
        .unwrap();
        drop(reused);
        assert!(audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).is_err());
    }

    #[test]
    fn verified_pinned_image_rejects_tampered_install() {
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let root = tempfile::tempdir().unwrap();
        let mut image = acquire_verified_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            false,
            |_, file| {
                file.write_all(&bytes)?;
                Ok(())
            },
        )
        .unwrap();
        let java = image.home().join("bin/java.exe");
        #[cfg(windows)]
        {
            assert!(fs::write(&java, b"tampered").is_err());
            assert!(fs::rename(&java, root.path().join("replaced-java.exe")).is_err());
            image
                .recheck_for(root.path(), &pin, &pin.artifacts[0])
                .unwrap();
            drop(image);
            fs::write(&java, b"tampered").unwrap();
            assert!(audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).is_err());
        }
        #[cfg(not(windows))]
        {
            fs::write(&java, b"tampered").unwrap();
            image
                .recheck_for(root.path(), &pin, &pin.artifacts[0])
                .unwrap();
            assert!(audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).is_err());
        }
    }

    #[cfg(windows)]
    #[test]
    fn held_verified_install_blocks_selected_writes_and_audit_finds_new_member() {
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let root = tempfile::tempdir().unwrap();
        let mut image = acquire_verified_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            false,
            |_, file| {
                file.write_all(&bytes)?;
                Ok(())
            },
        )
        .unwrap();
        let extra = image.home().join("lib/extra.dll");
        let inserted = fs::write(&extra, b"unexpected member").is_ok();
        let recheck = image
            .recheck_for(root.path(), &pin, &pin.artifacts[0])
            .map(|_| ());
        drop(image);
        if inserted {
            assert!(
                recheck.is_err(),
                "held directory membership must detect a new child"
            );
            assert!(audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).is_err());
        } else {
            recheck.unwrap();
        }
    }
    #[cfg(windows)]
    #[test]
    fn held_directory_membership_rejects_new_child_with_unchanged_metadata_observation() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("existing.dll"), b"existing").unwrap();
        let held = HeldInstalledEntry::open(directory.path(), false).unwrap();
        let before = held.handle.metadata().unwrap();
        held.recheck_with_metadata(|_| Ok(before.clone())).unwrap();

        fs::write(directory.path().join("new.dll"), b"new member").unwrap();
        // Reproduce Windows returning unchanged directory size/timestamps.
        // Object identity, safe path checks and member enumeration remain real.
        let error = held
            .recheck_with_metadata(|_| Ok(before.clone()))
            .unwrap_err();
        assert!(error.to_string().contains("directory membership changed"));
        assert!(held.recheck().is_err());
    }

    #[cfg(windows)]
    #[test]
    fn held_directory_membership_rejects_same_names_with_changed_member_kind() {
        let directory = tempfile::tempdir().unwrap();
        let child = directory.path().join("member");
        fs::write(&child, b"file").unwrap();
        let held = HeldInstalledEntry::open(directory.path(), false).unwrap();
        let before = held.handle.metadata().unwrap();
        held.recheck_with_metadata(|_| Ok(before.clone())).unwrap();

        fs::remove_file(&child).unwrap();
        fs::create_dir(&child).unwrap();
        let error = held
            .recheck_with_metadata(|_| Ok(before.clone()))
            .unwrap_err();
        assert!(error.to_string().contains("directory membership changed"));
    }

    #[test]
    fn verified_pinned_image_rejects_wrong_root_and_pin() {
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let root = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let mut image = acquire_verified_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            false,
            |_, file| {
                file.write_all(&bytes)?;
                Ok(())
            },
        )
        .unwrap();
        drop(
            image
                .recheck_for(other.path(), &pin, &pin.artifacts[0])
                .unwrap_err(),
        );
        let mut wrong_pin = pin.clone();
        wrong_pin.build = "b1367.23".to_owned();
        drop(
            image
                .recheck_for(root.path(), &wrong_pin, &pin.artifacts[0])
                .unwrap_err(),
        );
    }

    #[test]
    fn verified_zip_publishes_once_and_offline_reuses_exact_cache() {
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let root = tempfile::tempdir().unwrap();
        let home = acquire_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            false,
            |_, file| {
                file.write_all(&bytes)?;
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(
            home.file_name().expect("installation key"),
            fixture_paths(root.path(), &pin).home.file_name().unwrap()
        );
        assert_eq!(fs::read(home.join("bin/java.exe")).unwrap(), b"java");
        let reused =
            acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), true, |_, _| {
                panic!("offline cache hit must not fetch")
            })
            .unwrap();
        assert_eq!(reused, home);
    }

    #[test]
    fn explicit_audit_detects_modified_cached_java() {
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let root = tempfile::tempdir().unwrap();
        let home = acquire_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            false,
            |_, file| {
                file.write_all(&bytes)?;
                Ok(())
            },
        )
        .unwrap();
        fs::write(home.join("bin/java.exe"), b"evil").unwrap();
        let error = audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).unwrap_err();
        assert!(error.to_string().contains("does not match verified ZIP"));
    }

    #[test]
    fn explicit_audit_detects_modified_cached_modules() {
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let root = tempfile::tempdir().unwrap();
        let home = acquire_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            false,
            |_, file| {
                file.write_all(&bytes)?;
                Ok(())
            },
        )
        .unwrap();
        fs::write(home.join("lib/modules"), b"altered modules").unwrap();
        let error = audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).unwrap_err();
        assert!(error.to_string().contains("does not match verified ZIP"));
    }

    #[test]
    fn explicit_audit_detects_unexpected_cached_library() {
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let root = tempfile::tempdir().unwrap();
        let home = acquire_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            false,
            |_, file| {
                file.write_all(&bytes)?;
                Ok(())
            },
        )
        .unwrap();
        fs::write(home.join("lib/extra.dll"), b"unexpected library").unwrap();
        let error = audit_pinned_jbrsdk_zip(&pin, &pin.artifacts[0], root.path()).unwrap_err();
        assert!(error.to_string().contains("unexpected extra paths"));
    }

    #[test]
    fn missing_seal_requires_full_revalidation_before_reuse() {
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let root = tempfile::tempdir().unwrap();
        let home = acquire_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            false,
            |_, file| {
                file.write_all(&bytes)?;
                Ok(())
            },
        )
        .unwrap();
        let seal = fixture_paths(root.path(), &pin).seal;
        assert!(seal.is_file());
        fs::remove_file(seal).unwrap();
        fs::write(home.join("bin/java.exe"), b"altered").unwrap();
        drop(
            acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), true, |_, _| {
                panic!("offline reuse must not fetch")
            })
            .unwrap_err(),
        );
    }

    #[test]
    fn sealed_reuse_rejects_missing_required_file_and_changed_pin() {
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let root = tempfile::tempdir().unwrap();
        let home = acquire_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            false,
            |_, file| {
                file.write_all(&bytes)?;
                Ok(())
            },
        )
        .unwrap();
        let mut changed = pin.clone();
        changed.build = "different".to_owned();
        drop(
            acquire_pinned_jbrsdk_zip_with(
                &changed,
                &pin.artifacts[0],
                root.path(),
                true,
                |_, _| panic!("wrong pin must not fetch"),
            )
            .unwrap_err(),
        );
        fs::remove_file(home.join("lib/modules")).unwrap();
        drop(
            acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), true, |_, _| {
                panic!("incomplete install must not fetch")
            })
            .unwrap_err(),
        );
    }

    #[test]
    fn offline_missing_zip_never_fetches_or_publishes() {
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let root = tempfile::tempdir().unwrap();
        let error =
            acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), true, |_, _| {
                panic!("offline mode must not fetch")
            })
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("offline mode forbids downloading")
        );
        assert!(!fixture_paths(root.path(), &pin).archive.exists());
    }

    #[test]
    fn corrupt_download_and_cached_archive_fail_closed() {
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let root = tempfile::tempdir().unwrap();
        let error = acquire_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            false,
            |_, file| {
                file.write_all(b"wrong archive")?;
                Ok(())
            },
        )
        .unwrap_err();
        assert!(error.to_string().contains("SHA-512 mismatch"));
        let archive = fixture_paths(root.path(), &pin).archive;
        assert!(!archive.exists());
        fs::write(&archive, b"corrupt cache").unwrap();
        let error =
            acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, _| {
                panic!("corrupt cache must fail, not silently refetch")
            })
            .unwrap_err();
        assert!(error.to_string().contains("SHA-512 mismatch"));
        assert!(!fixture_paths(root.path(), &pin).home.exists());
    }

    #[test]
    fn unsafe_zip_does_not_publish_partial_installation() {
        for name in [
            "../escape",
            "sdk/../../escape",
            "sdk/C:/escape",
            "sdk/bin/CON",
        ] {
            let bytes = zip_bytes(&[
                ("sdk/bin/java.exe", b"java"),
                ("sdk/bin/javac.exe", b"javac"),
                (name, b"bad"),
            ]);
            let pin = pin_for(&bytes);
            let root = tempfile::tempdir().unwrap();
            let error = acquire_pinned_jbrsdk_zip_with(
                &pin,
                &pin.artifacts[0],
                root.path(),
                false,
                |_, file| {
                    file.write_all(&bytes)?;
                    Ok(())
                },
            )
            .unwrap_err();
            assert!(
                error.to_string().contains("Unsafe JBRSDK ZIP path"),
                "{error:?}"
            );
            assert!(!fixture_paths(root.path(), &pin).home.exists());
        }
    }

    #[test]
    fn missing_platform_and_tarball_do_not_float_to_another_artifact() {
        let bytes = sdk_zip();
        let mut pin = pin_for(&bytes);
        let pins = vec![pin.clone()];
        assert!(
            select_jdk_source(None, Some(&pins), 17, "linux-x64")
                .unwrap_err()
                .to_string()
                .contains("No Java 17 JBRSDK artifact is pinned")
        );
        let JdkSource::Pinned { .. } =
            select_jdk_source(None, Some(&pins), 17, "windows-x64").unwrap()
        else {
            panic!("expected exact Windows artifact")
        };
        pin.artifacts[0].url = pin.artifacts[0].url.replace(".zip", ".tar.gz");
        let root = tempfile::tempdir().unwrap();
        let error =
            acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, _| {
                panic!("unsupported tarball must not fetch")
            })
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("tar.gz acquisition is not supported")
        );
    }

    #[test]
    fn preexisting_non_directory_cache_component_is_rejected() {
        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("archives"), b"not a directory").unwrap();
        let error =
            acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, _| {
                panic!("unsafe cache path must not fetch")
            })
            .unwrap_err();
        assert!(error.to_string().contains("not a real directory"));
        assert!(!root.path().join("installs").exists());
    }

    #[test]
    fn preexisting_symlinked_cache_component_is_rejected_when_supported() {
        #[cfg(windows)]
        use std::os::windows::fs::symlink_dir;

        let bytes = sdk_zip();
        let pin = pin_for(&bytes);
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        #[cfg(windows)]
        let link = symlink_dir(outside.path(), root.path().join("archives"));
        #[cfg(unix)]
        let link = std::os::unix::fs::symlink(outside.path(), root.path().join("archives"));
        if let Err(error) = link {
            #[cfg(windows)]
            if error.kind() == io::ErrorKind::PermissionDenied || error.raw_os_error() == Some(1314)
            {
                return; // Creating symlinks can require Developer Mode or a privilege.
            }
            panic!("failed to create test symlink: {error}");
        }
        let error =
            acquire_pinned_jbrsdk_zip_with(&pin, &pin.artifacts[0], root.path(), false, |_, _| {
                panic!("symlinked cache path must not fetch")
            })
            .unwrap_err();
        assert!(error.to_string().contains("not a real directory"));
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    }

    #[test]
    #[ignore = "requires a separately downloaded, checksum-verified official JBRSDK17 ZIP"]
    fn official_jbrsdk17_zip_round_trips_through_cache() {
        let source = env::var_os("SFM_JBRSDK17_ZIP_TEST_ARCHIVE")
            .map(PathBuf::from)
            .expect("set SFM_JBRSDK17_ZIP_TEST_ARCHIVE to the official ZIP path");
        let pin = JdkPinV4 {
            major: 17,
            vendor: "JetBrains".to_owned(),
            version: "17.0.14".to_owned(),
            build: "b1367.22".to_owned(),
            flavor: "jbrsdk".to_owned(),
            artifacts: vec![JdkArtifactV4 {
                platform: "windows-x64".to_owned(),
                url: "https://cache-redirector.jetbrains.com/intellij-jbr/jbrsdk-17.0.14-windows-x64-b1367.22.zip".to_owned(),
                sha512: "3b5101101a46778c5b1cc572adef03bffceb338284d4e03d2fe70a72fb52fb2e1ee1d2e1c0b548c86e9092f776d3ca910669326531d1a5f8ab4521ad1b6d868c".to_owned(),
            }],
        };
        let root = tempfile::tempdir().unwrap();
        let home = acquire_pinned_jbrsdk_zip_with(
            &pin,
            &pin.artifacts[0],
            root.path(),
            false,
            |_, destination| {
                io::copy(&mut File::open(&source)?, destination)?;
                Ok(())
            },
        )
        .unwrap();
        assert!(home.join("bin/java.exe").is_file());
        assert!(home.join("bin/javac.exe").is_file());
        let resolved = resolve_java_for_lockfile(
            &MinecraftToolchainEnvironment::default(),
            None,
            Some(slice::from_ref(&pin)),
            17,
            root.path(),
            true,
        )
        .unwrap();
        assert_eq!(resolved.major_version, 17);
        assert!(resolved.version_output.contains("JBR-17.0.14+1-1367.22"));
        assert_eq!(resolved.selection, "lockfile-pin");
        assert_eq!(
            resolved.pin_url.as_deref(),
            Some(pin.artifacts[0].url.as_str())
        );
        assert_eq!(
            resolved.pin_sha512.as_deref(),
            Some(pin.artifacts[0].sha512.as_str())
        );
    }
}
