use super::archive_identity::is_linux_tar;
use super::archive_identity::verify_archive_identity;
use super::cache_filesystem::is_real_file;
use super::cache_filesystem::is_reparse_point;
use super::cache_filesystem::publish_destination;
use super::cache_filesystem::rename_directory_with_windows_retry;
use super::install_receipt::SEALED_RECEIPT_SCHEMA;
use super::install_receipt::check_installed_receipt;
use super::install_receipt::read_seal;
use super::install_receipt::receipt;
use super::install_receipt::write_seal;
use super::verified_archive::open_held_archive;
use super::verified_archive::verify_archive_sha512;
use crate::artifact_lock::ArtifactLock;
use crate::file_identity;
use crate::toolchain_lockfile_schema::version::v4::JdkArtifactV4;
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
use eyre::Context as _;
use std::fs;
#[cfg(windows)]
use std::io;
use std::path::Path;
use std::path::PathBuf;

/// Paths for one validated `JetBrains` distribution. Its checksum authenticates the download.
pub(crate) struct JdkCachePaths {
    pub(crate) archive: PathBuf,
    pub(crate) home: PathBuf,
    pub(super) seal: PathBuf,
    pub(super) lock: PathBuf,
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

    pub(super) fn legacy(cache: &Path, artifact: &JdkArtifactV4) -> Self {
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
    pub(super) fn adopt(
        &self,
        cache: &Path,
        pin: &JdkPinV4,
        artifact: &JdkArtifactV4,
    ) -> eyre::Result<()> {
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

pub(super) fn archive_name(slot: &str, artifact: &JdkArtifactV4) -> String {
    let extension = if is_linux_tar(artifact) {
        "tar.gz"
    } else {
        "zip"
    };
    format!("{slot}.{extension}")
}
