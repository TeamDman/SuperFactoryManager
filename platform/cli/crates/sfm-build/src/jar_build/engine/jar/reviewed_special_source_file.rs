use super::specialsource_launch::SPECIALSOURCE_LOCAL_FILE_LIMIT;
use super::specialsource_launch::require_specialsource_normal_absolute_path;
use crate::file_identity;
use crate::jar_build::engine::compile::require_named_regular_file;
use crate::source_projection;
use sfm_core::hash::ContentHash;
use std::fs;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use std::time::SystemTime;

pub(in crate::jar_build::engine) struct ReviewedSpecialSourceFile {
    pub(in crate::jar_build::engine) path: PathBuf,
    pub(in crate::jar_build::engine) held: File,
    pub(in crate::jar_build::engine) identity: file_identity::FileIdentity,
    pub(in crate::jar_build::engine) content_hash: ContentHash,
    pub(in crate::jar_build::engine) bytes: u64,
    pub(in crate::jar_build::engine) modified: SystemTime,
}

impl ReviewedSpecialSourceFile {
    pub(in crate::jar_build::engine) fn read(
        path: &Path,
        expected: &ContentHash,
    ) -> eyre::Result<Self> {
        require_specialsource_normal_absolute_path(path)?;
        let parent = path
            .parent()
            .ok_or_else(|| eyre::eyre!("reviewed SpecialSource input lacks a parent"))?;
        source_projection::checked_path::checked_directory(parent)?;
        require_named_regular_file(path, &fs::symlink_metadata(path)?)?;
        let mut held = File::open(path)?;
        let before = held.metadata()?;
        require_named_regular_file(path, &before)?;
        eyre::ensure!(
            before.len() > 0 && before.len() <= SPECIALSOURCE_LOCAL_FILE_LIMIT,
            "reviewed SpecialSource input is empty or exceeds its bound"
        );
        let identity = file_identity::file_identity(&held)?;
        let modified = before.modified()?;
        let mut bytes = Vec::new();
        (&mut held)
            .take(SPECIALSOURCE_LOCAL_FILE_LIMIT + 1)
            .read_to_end(&mut bytes)?;
        let after = held.metadata()?;
        eyre::ensure!(
            u64::try_from(bytes.len())? == before.len()
                && after.len() == before.len()
                && after.modified()? == modified
                && file_identity::file_identity(&held)? == identity,
            "reviewed SpecialSource input changed during its verified read"
        );
        let current = File::open(path)?;
        eyre::ensure!(
            file_identity::file_identity(&current)? == identity,
            "reviewed SpecialSource input path was replaced during its verified read"
        );
        let content_hash = ContentHash::from_bytes(&bytes, expected.algorithm);
        eyre::ensure!(
            content_hash == *expected,
            "reviewed SpecialSource input differs from its exact expected bytes"
        );
        Ok(Self {
            path: path.to_path_buf(),
            held,
            identity,
            content_hash,
            bytes: before.len(),
            modified,
        })
    }

    pub(in crate::jar_build::engine) fn recheck(&self) -> eyre::Result<()> {
        let current = Self::read(&self.path, &self.content_hash)?;
        eyre::ensure!(
            current.identity == self.identity
                && current.bytes == self.bytes
                && current.modified == self.modified
                && file_identity::file_identity(&self.held)? == self.identity,
            "reviewed SpecialSource input identity changed before launch"
        );
        Ok(())
    }
}
