use super::cache_filesystem::is_reparse_point;
use super::zip_extraction::MAX_ZIP_ENTRIES;
use crate::file_identity;
use std::collections::BTreeMap;
#[cfg(windows)]
use std::ffi::OsString;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io;
use std::path::Path;
use std::path::PathBuf;
#[cfg(windows)]
use std::time::SystemTime;

// A completed install is immutable to SFM writers and sealed after full
// ZIP comparison. Normal reuse holds launch-critical paths and compares only
// direct member names/kinds of their held directories; no child payloads or
// recursive trees are read. Explicit audit performs the full ZIP comparison.
#[cfg(windows)]
#[derive(Debug)]
pub(super) struct HeldInstalledEntry {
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
    pub(super) fn open(path: &Path, is_file: bool) -> eyre::Result<Self> {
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

    pub(super) fn recheck(&self) -> eyre::Result<()> {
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

#[cfg(test)]
#[path = "tests/held_directory_membership_tests.rs"]
mod held_directory_membership_tests;
