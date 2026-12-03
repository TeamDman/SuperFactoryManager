use super::specialsource_launch::SPECIALSOURCE_LAUNCH_CWD_LIMIT;
use super::specialsource_launch::keep_specialsource_scratch;
use super::specialsource_launch::specialsource_path_utf16_units;
use crate::file_identity;
use crate::jar_build::engine::ENGINE_TRACE_TARGET;
use crate::source_projection;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::path::Path;
use std::path::PathBuf;

pub(in crate::jar_build::engine) struct RetainedSpecialSourceScratch {
    pub(in crate::jar_build::engine) path: PathBuf,
    pub(in crate::jar_build::engine) held: File,
    pub(in crate::jar_build::engine) identity: file_identity::FileIdentity,
}

pub(in crate::jar_build::engine) fn open_specialsource_directory(
    path: &Path,
) -> eyre::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        // The existing standard-library directory-open flag, not a new handle
        // wrapper or windows-rs feature. `File` owns and closes this handle.
        options.custom_flags(0x0200_0000) // FILE_FLAG_BACKUP_SEMANTICS
    };
    Ok(options.open(path)?)
}

impl RetainedSpecialSourceScratch {
    pub(in crate::jar_build::engine) fn create(root: &Path) -> eyre::Result<Self> {
        eyre::ensure!(
            specialsource_path_utf16_units(root)? + 32 < SPECIALSOURCE_LAUNCH_CWD_LIMIT,
            "reviewed SpecialSource temp root cannot provide a bounded short cwd"
        );
        source_projection::checked_path::checked_directory(root)?;
        let owner = tempfile::Builder::new()
            .prefix("sfm-ss-")
            .tempdir_in(root)?;
        // Keep every first-proof scratch directory, including errors/crashes.
        // No Drop cleanup can erase a JVM's hs_err report after a failure.
        let path = keep_specialsource_scratch(owner);
        tracing::info!(target: ENGINE_TRACE_TARGET, scratch = %path.display(), "specialsource_scratch_retained");
        eyre::ensure!(
            specialsource_path_utf16_units(&path)? < SPECIALSOURCE_LAUNCH_CWD_LIMIT,
            "reviewed SpecialSource created scratch exceeds the cwd bound; retained for inspection"
        );
        source_projection::checked_path::checked_directory(&path)?;
        let held = open_specialsource_directory(&path)?;
        let identity = file_identity::file_identity(&held)?;
        let scratch = Self {
            path,
            held,
            identity,
        };
        scratch.recheck_empty()?;
        Ok(scratch)
    }

    pub(in crate::jar_build::engine) fn recheck_empty(&self) -> eyre::Result<()> {
        source_projection::checked_path::checked_directory(&self.path)?;
        let current = open_specialsource_directory(&self.path)?;
        eyre::ensure!(
            file_identity::file_identity(&self.held)? == self.identity
                && file_identity::file_identity(&current)? == self.identity
                && fs::read_dir(&self.path)?.next().is_none(),
            "reviewed SpecialSource scratch was replaced or is no longer empty"
        );
        Ok(())
    }
}
