use super::cache_filesystem::is_reparse_point;
use reqwest::blocking;
use sha2::Digest as _;
use sha2::Sha512;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io::Read as _;
use std::io::Seek as _;
use std::io::Write as _;
use std::path::Path;
use std::time::Duration;
use zip::ZipArchive;

pub(super) const MAX_ARCHIVE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

pub(super) fn fetch_zip_url(url: &str, destination: &mut File) -> eyre::Result<()> {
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

pub(super) fn open_held_archive(path: &Path) -> eyre::Result<File> {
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

pub(super) fn open_verified_archive(path: &Path, expected: &str) -> eyre::Result<ZipArchive<File>> {
    let mut file = open_held_archive(path)?;
    verify_archive_sha512(&mut file, expected)
        .map_err(|error| eyre::eyre!("Failed to verify JBRSDK ZIP {}: {error}", path.display()))?;
    file.rewind()?;
    Ok(ZipArchive::new(file)?)
}

pub(super) fn verify_archive_sha512(file: &mut File, expected: &str) -> eyre::Result<()> {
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
