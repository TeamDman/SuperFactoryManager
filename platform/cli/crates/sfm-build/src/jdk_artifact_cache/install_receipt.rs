use super::cache_filesystem::is_real_dir;
use super::cache_filesystem::is_real_file;
use super::cache_filesystem::is_reparse_point;
use super::cache_filesystem::publish_destination;
use super::jdk_home::has_jdk_executables;
use crate::toolchain_lockfile_schema::version::v4::JdkArtifactV4;
use crate::toolchain_lockfile_schema::version::v4::JdkPinV4;
use std::fs;
use std::fs::OpenOptions;
use std::io;
use std::io::Write as _;
use std::path::Path;

pub(super) const RECEIPT_NAME: &str = ".sfm-jbrsdk-receipt";
pub(super) const SEALED_RECEIPT_SCHEMA: &str = "sfm-jbrsdk-sealed-v2\n";

pub(super) fn receipt(pin: &JdkPinV4, artifact: &JdkArtifactV4) -> String {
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

pub(super) fn write_receipt(home: &Path, expected: &str) -> eyre::Result<()> {
    let path = home.join(RECEIPT_NAME);
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(expected.as_bytes())?;
    file.sync_all()?;
    Ok(())
}

pub(super) fn read_seal(path: &Path, expected: &str) -> eyre::Result<bool> {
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

pub(super) fn write_seal(path: &Path, expected: &str) -> eyre::Result<()> {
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

pub(super) fn check_installed_receipt(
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
