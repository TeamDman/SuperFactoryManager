use crate::file_identity::FileIdentity;
use crate::file_identity::file_identity;
use crate::source_projection::candidate_lock::checked_file;
use crate::source_projection::candidate_lock::is_reparse;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use std::collections::BTreeMap;
use std::fs::File;
use std::fs::OpenOptions;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

/// Files opened during a JUnit admission. Their handles, authority metadata
/// and platform change observations live through the final Java effect.
#[derive(Clone, Debug, Default)]
pub(super) struct ObservedInputs {
    enabled: bool,
    files: BTreeMap<PathBuf, Arc<InputFile>>,
    #[cfg(target_os = "linux")]
    events: Option<Arc<rustix::fd::OwnedFd>>,
    #[cfg(target_os = "linux")]
    directories: std::collections::HashSet<PathBuf>,
}

#[derive(Debug)]
struct InputFile {
    root: PathBuf,
    relative: String,
    file: File,
    identity: FileIdentity,
    metadata_bytes: Option<Vec<u8>>,
    #[cfg(all(unix, not(target_os = "linux")))]
    changed: (i64, i64),
}

impl ObservedInputs {
    pub(super) fn capturing() -> Self {
        Self {
            enabled: true,
            ..Default::default()
        }
    }

    pub(super) fn read(
        &mut self,
        root: &Path,
        relative: &str,
        limit: u64,
        metadata: bool,
    ) -> Result<Vec<u8>> {
        if !self.enabled {
            return super::read_bounded_input(root, relative, limit);
        }
        let path = checked_file(root, relative)?;
        if let Some(previous) = self
            .files
            .get(&path)
            .and_then(|file| file.metadata_bytes.as_ref())
        {
            ensure!(
                previous.len() as u64 <= limit,
                "JUnit input exceeds the read budget"
            );
            return Ok(previous.clone());
        }
        #[cfg(target_os = "linux")]
        self.watch(&path)?;
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
            use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
            options
                .share_mode(FILE_SHARE_READ.0)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0);
        }
        let mut file = options
            .open(&path)
            .wrap_err_with(|| format!("opening reviewed JUnit input {}", path.display()))?;
        let info = file.metadata()?;
        ensure!(
            info.is_file() && !is_reparse(&info) && info.len() <= limit,
            "invalid JUnit input {}",
            path.display()
        );
        let id = file_identity(&file)?;
        let mut bytes = Vec::new();
        (&mut file)
            .take(limit.saturating_add(1))
            .read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 <= limit,
            "JUnit input exceeded the read budget"
        );
        let retained = InputFile {
            root: root.to_owned(),
            relative: relative.to_owned(),
            file,
            identity: id,
            metadata_bytes: metadata.then(|| bytes.clone()),
            #[cfg(all(unix, not(target_os = "linux")))]
            changed: change_time(&info),
        };
        self.files.insert(path, Arc::new(retained));
        Ok(bytes)
    }

    pub(super) fn recheck(&self) -> Result<()> {
        #[cfg(target_os = "linux")]
        if let Some(events) = &self.events {
            use rustix::event::PollFd;
            use rustix::event::PollFlags;
            use rustix::event::Timespec;
            use rustix::event::poll;
            ensure!(
                poll(
                    &mut [PollFd::new(&**events, PollFlags::IN)],
                    Some(&Timespec::default())
                )? == 0,
                "reviewed JUnit inputs changed during invocation"
            );
        }
        for file in self.files.values() {
            let path = checked_file(&file.root, &file.relative)?;
            let current = File::open(&path)?;
            ensure!(
                file_identity(&current)? == file.identity && !is_reparse(&file.file.metadata()?),
                "reviewed JUnit input was replaced: {}",
                path.display()
            );
            #[cfg(all(unix, not(target_os = "linux")))]
            ensure!(
                change_time(&current.metadata()?) == file.changed,
                "reviewed JUnit input changed: {}",
                path.display()
            );
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn watch(&mut self, path: &Path) -> Result<()> {
        use rustix::fs::inotify::CreateFlags;
        use rustix::fs::inotify::WatchFlags;
        use rustix::fs::inotify::add_watch;
        use rustix::fs::inotify::init;
        if self.events.is_none() {
            self.events = Some(Arc::new(init(
                CreateFlags::CLOEXEC | CreateFlags::NONBLOCK,
            )?));
        }
        let fd = self
            .events
            .as_ref()
            .ok_or_else(|| eyre::eyre!("missing JUnit input observer"))?;
        let moves = WatchFlags::MOVE_SELF | WatchFlags::DELETE_SELF | WatchFlags::DONT_FOLLOW;
        for dir in path.ancestors().skip(1) {
            if self.directories.insert(dir.to_owned()) {
                add_watch(&**fd, dir, moves)?;
            }
        }
        add_watch(&**fd, path, moves | WatchFlags::MODIFY | WatchFlags::ATTRIB)?;
        Ok(())
    }
}

#[cfg(all(unix, not(target_os = "linux")))]
fn change_time(info: &std::fs::Metadata) -> (i64, i64) {
    use std::os::unix::fs::MetadataExt;
    (info.ctime(), info.ctime_nsec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rechecks_hold_or_detect_a_same_length_rewrite() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let input = temp.path().join("fixture.jar");
        std::fs::write(&input, b"original")?;
        let mut observed = ObservedInputs::capturing();
        assert_eq!(
            observed.read(temp.path(), "fixture.jar", 8, false)?,
            b"original"
        );
        observed.recheck()?;
        if std::fs::write(&input, b"modified").is_ok() {
            assert!(observed.recheck().is_err());
        }
        Ok(())
    }
}
