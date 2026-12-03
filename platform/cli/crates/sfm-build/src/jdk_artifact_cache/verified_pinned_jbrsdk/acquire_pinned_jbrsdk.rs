use super::super::JdkCachePaths;
use super::super::archive_identity::is_linux_tar;
use super::super::audit_pinned_jbrsdk::verify_installed_home;
use super::super::cache_filesystem::ensure_safe_cache_dir;
use super::super::cache_filesystem::is_reparse_point;
use super::super::cache_filesystem::publish_destination;
use super::super::cache_filesystem::rename_directory_with_windows_retry;
#[cfg(windows)]
use super::super::held_installed_tree::HeldInstalledTree;
use super::super::install_receipt::SEALED_RECEIPT_SCHEMA;
use super::super::install_receipt::check_installed_receipt;
use super::super::install_receipt::read_seal;
use super::super::install_receipt::receipt;
use super::super::install_receipt::write_receipt;
use super::super::install_receipt::write_seal;
use super::super::jdk_home::locate_jdk_home;
use super::super::linux_tar;
use super::super::linux_tar::Operation as TarOperation;
use super::super::verified_archive::fetch_zip_url;
use super::super::verified_archive::open_held_archive;
use super::super::verified_archive::open_verified_archive;
use super::super::verified_archive::verify_archive_sha512;
use super::super::zip_extraction::extract_zip_safely;
use super::VerifiedPinnedJbrsdk;
use super::open_sealed_sdk;
use crate::artifact_lock::ArtifactLock;
use crate::duration_watchdog::DurationWatchdogGuard;
use crate::duration_watchdog::expected_duration_for_phase;
use crate::jdk_install_control::InstallControl;
use crate::toolchain_lockfile_schema::version::v4::JdkArtifactV4;
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
use eyre::Context as _;
use std::fs;
use std::fs::File;
use std::io;
use std::io::Write as _;
use std::path::Path;
use std::path::PathBuf;
use std::time::Instant;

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
pub(in crate::jdk_artifact_cache) fn acquire_pinned_jbrsdk_zip_with(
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

pub(in crate::jdk_artifact_cache) fn acquire_verified_pinned_jbrsdk_zip_with(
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
pub(in crate::jdk_artifact_cache) fn acquire_with_control(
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
        target: "sfm_build::jdk_artifact_cache",
        phase = "warm_sdk_initial_archive_sha512",
        elapsed_ms = archive_started.elapsed().as_millis(),
        "warm_run_stage"
    );
    match fs::symlink_metadata(&installed) {
        Ok(_) => {
            let install_started = Instant::now();
            verify_installed_home(&installed, artifact, &expected_receipt, &mut verified_zip)?;
            tracing::info!(
                target: "sfm_build::jdk_artifact_cache",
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
