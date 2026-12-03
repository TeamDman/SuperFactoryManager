use super::JdkCachePaths;
use super::archive_identity::is_linux_tar;
use super::cache_filesystem::is_real_dir;
use super::cache_filesystem::is_real_file;
use super::cache_filesystem::is_reparse_point;
use super::cache_filesystem::require_existing_safe_cache_dir;
use super::install_receipt::RECEIPT_NAME;
use super::install_receipt::check_installed_receipt;
use super::install_receipt::receipt;
use super::jdk_home::has_jdk_executables;
use super::linux_tar;
use super::linux_tar::Operation as TarOperation;
use super::verified_archive::open_held_archive;
use super::verified_archive::open_verified_archive;
use super::zip_extraction::MAX_EXTRACTED_BYTES;
use super::zip_extraction::safe_zip_name;
use crate::artifact_lock::ArtifactLock;
use crate::jdk_install_control::InstallControl;
use crate::toolchain_lockfile_schema::version::v4::JdkArtifactV4;
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
use eyre::Context as _;
use std::collections::BTreeMap;
use std::fs;
use std::fs::File;
use std::io::Read as _;
use std::path::Path;
use std::path::PathBuf;
use zip::ZipArchive;
use zip::read::ZipFile;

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

pub(super) fn verify_installed_home(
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
