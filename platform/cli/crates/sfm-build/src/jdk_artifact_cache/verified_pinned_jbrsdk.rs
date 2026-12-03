#[cfg(windows)]
use super::JdkCachePaths;
#[cfg(windows)]
use super::cache_filesystem::check_cache_dir;
use super::cache_filesystem::is_real_file;
use super::cache_filesystem::require_existing_safe_cache_dir;
#[cfg(windows)]
use super::held_installed_tree::HeldInstalledTree;
#[cfg(windows)]
use super::install_receipt::SEALED_RECEIPT_SCHEMA;
use super::install_receipt::check_installed_receipt;
#[cfg(windows)]
use super::install_receipt::read_seal;
use super::install_receipt::receipt;
use super::verified_archive::open_held_archive;
use crate::file_identity;
use crate::jdk_install_control::InstallControl;
use crate::toolchain_lockfile_schema::version::v4::JdkArtifactV4;
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
use std::fs::File;
use std::path::Path;
use std::path::PathBuf;
#[cfg(windows)]
use std::time::Instant;

mod acquire_pinned_jbrsdk;

pub use acquire_pinned_jbrsdk::acquire_pinned_jbrsdk_zip;
#[cfg(test)]
pub(super) use acquire_pinned_jbrsdk::acquire_pinned_jbrsdk_zip_with;
pub(crate) use acquire_pinned_jbrsdk::acquire_verified_pinned_jbrsdk_zip;
#[cfg(test)]
pub(super) use acquire_pinned_jbrsdk::acquire_verified_pinned_jbrsdk_zip_with;
#[cfg(target_os = "linux")]
#[cfg(test)]
pub(super) use acquire_pinned_jbrsdk::acquire_with_control;
pub use acquire_pinned_jbrsdk::install_verified_pinned_jbrsdk;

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
            target: "sfm_build::jdk_artifact_cache",
            phase = "warm_sdk_installed_held_identity",
            elapsed_ms = held_started.elapsed().as_millis(),
            "warm_run_stage"
        );
        Ok(())
    }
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
    tracing::info!(target: "sfm_build::jdk_artifact_cache", phase = "warm_sdk_sealed_reuse", "warm_run_stage");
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
