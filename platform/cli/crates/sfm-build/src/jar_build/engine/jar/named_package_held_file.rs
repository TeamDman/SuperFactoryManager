use super::named_jar::require_named_jar_path;
use super::reviewed_special_source_file::ReviewedSpecialSourceFile;
use crate::file_identity;
use crate::jar_build::engine::compile::require_named_regular_file;
use crate::source_projection;
use sfm_core::hash::ContentHash;
use std::fs;
use std::fs::File;
use std::path::Path;
use std::path::PathBuf;
use std::time::SystemTime;

pub(in crate::jar_build::engine) enum NamedPackageHeldFile {
    NonEmpty(ReviewedSpecialSourceFile),
    EmptyMixin {
        path: PathBuf,
        held: File,
        identity: file_identity::FileIdentity,
        modified: SystemTime,
        content_hash: ContentHash,
    },
}

impl NamedPackageHeldFile {
    pub(in crate::jar_build::engine) fn read(
        role: &str,
        path: &Path,
        expected: &ContentHash,
    ) -> eyre::Result<Self> {
        if role != "package_mixin_reobfuscation" || fs::symlink_metadata(path)?.len() != 0 {
            return Ok(Self::NonEmpty(ReviewedSpecialSourceFile::read(
                path, expected,
            )?));
        }
        require_named_jar_path(path)?;
        source_projection::checked_path::checked_directory(
            path.parent()
                .ok_or_else(|| eyre::eyre!("empty mixin mapping has no parent"))?,
        )?;
        require_named_regular_file(path, &fs::symlink_metadata(path)?)?;
        let held = File::open(path)?;
        let metadata = held.metadata()?;
        require_named_regular_file(path, &metadata)?;
        let identity = file_identity::file_identity(&held)?;
        let modified = metadata.modified()?;
        let content_hash = ContentHash::from_bytes(&[], expected.algorithm);
        let after = held.metadata()?;
        let current = File::open(path)?;
        eyre::ensure!(
            metadata.len() == 0
                && after.len() == 0
                && after.modified()? == modified
                && current.metadata()?.len() == 0
                && file_identity::file_identity(&held)? == identity
                && file_identity::file_identity(&current)? == identity
                && content_hash == *expected,
            "exact empty mixin mapping changed or lost its expected byte identity"
        );
        Ok(Self::EmptyMixin {
            path: path.to_path_buf(),
            held,
            identity,
            modified,
            content_hash,
        })
    }
    pub(in crate::jar_build::engine) fn path(&self) -> &Path {
        match self {
            Self::NonEmpty(file) => &file.path,
            Self::EmptyMixin { path, .. } => path,
        }
    }
    pub(in crate::jar_build::engine) fn content_hash(&self) -> ContentHash {
        match self {
            Self::NonEmpty(file) => file.content_hash,
            Self::EmptyMixin { content_hash, .. } => *content_hash,
        }
    }
    pub(in crate::jar_build::engine) fn bytes(&self) -> u64 {
        match self {
            Self::NonEmpty(file) => file.bytes,
            Self::EmptyMixin { .. } => 0,
        }
    }
    pub(in crate::jar_build::engine) fn recheck(&self) -> eyre::Result<()> {
        match self {
            Self::NonEmpty(file) => file.recheck(),
            Self::EmptyMixin {
                path,
                held,
                identity,
                modified,
                content_hash,
            } => {
                let current = Self::read("package_mixin_reobfuscation", path, content_hash)?;
                let Self::EmptyMixin {
                    identity: current_identity,
                    modified: current_modified,
                    ..
                } = current
                else {
                    eyre::bail!("empty mixin mapping became nonempty");
                };
                eyre::ensure!(
                    current_identity == *identity
                        && current_modified == *modified
                        && held.metadata()?.len() == 0
                        && held.metadata()?.modified()? == *modified
                        && file_identity::file_identity(held)? == *identity,
                    "empty mixin mapping changed before delegation"
                );
                Ok(())
            }
        }
    }
}
