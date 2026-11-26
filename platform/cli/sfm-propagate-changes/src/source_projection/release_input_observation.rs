//! A native build passes generated project paths to Java tools. Observe their
//! source namespaces before reading any bytes and keep that observation alive
//! through publication. An event invalidates the entire invocation, including
//! edits that restore the original size, timestamp or contents.

use eyre::Result;
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Debug)]
pub(crate) struct ReleaseInputObservation(platform::Observation);

impl ReleaseInputObservation {
    pub(super) fn start<'a>(
        root: &Path,
        selected: impl Iterator<Item = &'a String>,
    ) -> Result<Self> {
        let mut trees = BTreeSet::new();
        let mut leaves = Vec::new();
        for output in selected {
            if let Some((first, _)) = output.split_once('/') {
                trees.insert(first);
            } else {
                leaves.push(output.as_str());
            }
        }
        let tree_paths: Vec<_> = trees.into_iter().map(|name| root.join(name)).collect();
        Ok(Self(platform::Observation::start(
            root,
            &tree_paths,
            &leaves,
        )?))
    }

    /// Register each tree entry before reading it or descending into it.
    pub(crate) fn begin_tree(root: &Path) -> Result<Self> {
        #[cfg(windows)]
        let observation = platform::Observation::start(root, &[root.to_owned()], &[])?;
        #[cfg(target_os = "linux")]
        let observation = {
            let observation = platform::Observation::root(root)?;
            observation.entry(root, true)?;
            observation
        };
        Ok(Self(observation))
    }

    #[cfg(windows)]
    pub(crate) fn begin_held_output_tree(root: &Path) -> Result<Self> {
        Ok(Self(platform::Observation::held_output_tree(root)?))
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn entry(&self, path: &Path, directory: bool) -> Result<()> {
        self.0.entry(path, directory)
    }

    pub(crate) fn check(&self) -> Result<()> {
        self.0.check()
    }

    #[cfg(windows)]
    pub(super) fn with_files(mut self, files: Vec<std::fs::File>) -> Self {
        self.0.hold_files(files);
        self
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use crate::source_projection::candidate_lock::checked_directory;
    use crate::source_projection::candidate_lock::is_reparse;
    use eyre::WrapErr as _;
    use eyre::ensure;
    use std::fs::File;
    use std::fs::OpenOptions;
    use std::os::windows::ffi::OsStrExt as _;
    use std::os::windows::fs::OpenOptionsExt as _;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Foundation::WAIT_FAILED;
    use windows::Win32::Foundation::WAIT_TIMEOUT;
    use windows::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
    use windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
    use windows::Win32::Storage::FileSystem::FILE_NOTIFY_CHANGE;
    use windows::Win32::Storage::FileSystem::FILE_NOTIFY_CHANGE_ATTRIBUTES;
    use windows::Win32::Storage::FileSystem::FILE_NOTIFY_CHANGE_DIR_NAME;
    use windows::Win32::Storage::FileSystem::FILE_NOTIFY_CHANGE_FILE_NAME;
    use windows::Win32::Storage::FileSystem::FILE_NOTIFY_CHANGE_LAST_WRITE;
    use windows::Win32::Storage::FileSystem::FILE_NOTIFY_CHANGE_SIZE;
    use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
    use windows::Win32::Storage::FileSystem::FindCloseChangeNotification;
    use windows::Win32::Storage::FileSystem::FindFirstChangeNotificationW;
    use windows::Win32::System::Threading::WaitForSingleObject;
    use windows::core::PCWSTR;

    #[derive(Debug)]
    struct ChangeNotification(HANDLE);

    // Win32 notification handles support concurrent zero-time waits from any
    // thread. Only the owner closes the handle, after all borrows have ended.
    unsafe impl Send for ChangeNotification {}
    unsafe impl Sync for ChangeNotification {}

    impl Drop for ChangeNotification {
        fn drop(&mut self) {
            // SAFETY: this is the handle returned by FindFirstChangeNotificationW.
            unsafe {
                let _ = FindCloseChangeNotification(self.0);
            }
        }
    }

    impl ChangeNotification {
        fn start(path: &Path, subtree: bool, filters: FILE_NOTIFY_CHANGE) -> Result<Self> {
            let wide: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            // SAFETY: wide is a live NUL-terminated UTF-16 path for this call.
            Ok(Self(
                unsafe { FindFirstChangeNotificationW(PCWSTR(wide.as_ptr()), subtree, filters) }
                    .wrap_err_with(|| {
                        format!("cannot observe release inputs in {}", path.display())
                    })?,
            ))
        }
    }

    #[derive(Debug)]
    pub(super) struct Observation {
        notifications: Vec<ChangeNotification>,
        leases: Vec<File>,
    }

    impl Observation {
        pub(super) fn start(
            root: &Path,
            trees: &[std::path::PathBuf],
            _leaves: &[&str],
        ) -> Result<Self> {
            Self::start_with_filters(
                root,
                trees,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_DIR_NAME
                    | FILE_NOTIFY_CHANGE_ATTRIBUTES
                    | FILE_NOTIFY_CHANGE_SIZE
                    | FILE_NOTIFY_CHANGE_LAST_WRITE,
            )
        }

        pub(super) fn held_output_tree(root: &Path) -> Result<Self> {
            // A freshly populated NTFS directory may deliver its own delayed last-write
            // notification. The caller verifies every output against its manifest while
            // holding a file handle that denies writes and deletes until publication ends.
            Self::start_with_filters(
                root,
                &[root.to_owned()],
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_DIR_NAME
                    | FILE_NOTIFY_CHANGE_ATTRIBUTES
                    | FILE_NOTIFY_CHANGE_SIZE,
            )
        }

        fn start_with_filters(
            root: &Path,
            trees: &[std::path::PathBuf],
            filters: FILE_NOTIFY_CHANGE,
        ) -> Result<Self> {
            let mut leases = Vec::new();
            let hold_directory = |path: &Path| -> Result<File> {
                let file = OpenOptions::new()
                    .read(true)
                    .share_mode(FILE_SHARE_READ.0)
                    .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0 | FILE_FLAG_BACKUP_SEMANTICS.0)
                    .open(path)
                    .wrap_err_with(|| format!("cannot hold release input {}", path.display()))?;
                let metadata = file.metadata()?;
                ensure!(
                    !is_reparse(&metadata) && metadata.is_dir(),
                    "unexpected release input at {}",
                    path.display()
                );
                Ok(file)
            };
            leases.push(hold_directory(root)?);
            let mut notifications = Vec::new();
            if !trees.iter().any(|tree| tree == root) {
                notifications.push(ChangeNotification::start(
                    root,
                    false,
                    FILE_NOTIFY_CHANGE_FILE_NAME,
                )?);
            }
            for path in trees {
                let tree = checked_directory(path)?;
                if path != root {
                    leases.push(hold_directory(&tree)?);
                }
                notifications.push(ChangeNotification::start(&tree, true, filters)?);
            }
            Ok(Self {
                notifications,
                leases,
            })
        }

        pub(super) fn hold_files(&mut self, files: Vec<File>) {
            self.leases.extend(files);
        }

        pub(super) fn check(&self) -> Result<()> {
            for watch in &self.notifications {
                // SAFETY: the owner keeps the notification live. Never rearm
                // it, so a change remains visible to all subsequent consumers.
                let status = unsafe { WaitForSingleObject(watch.0, 0) };
                if status == WAIT_FAILED {
                    return Err(std::io::Error::last_os_error().into());
                }
                ensure!(
                    status == WAIT_TIMEOUT,
                    "generated release inputs changed during native build"
                );
            }
            Ok(())
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use eyre::WrapErr as _;
    use eyre::ensure;
    use rustix::event::PollFd;
    use rustix::event::PollFlags;
    use rustix::event::Timespec;
    use rustix::event::poll;
    use rustix::fd::OwnedFd;
    use rustix::fs::inotify::CreateFlags;
    use rustix::fs::inotify::WatchFlags;
    use rustix::fs::inotify::add_watch;
    use rustix::fs::inotify::init;

    #[derive(Debug)]
    pub(super) struct Observation(OwnedFd);

    impl Observation {
        pub(super) fn root(root: &Path) -> Result<Self> {
            let fd = init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)?;
            for ancestor in root.ancestors() {
                add_watch(
                    &fd,
                    ancestor,
                    WatchFlags::MOVE_SELF | WatchFlags::DELETE_SELF | WatchFlags::DONT_FOLLOW,
                )?;
            }
            Ok(Self(fd))
        }

        pub(super) fn entry(&self, path: &Path, directory: bool) -> Result<()> {
            let mut changes = WatchFlags::MODIFY
                | WatchFlags::ATTRIB
                | WatchFlags::MOVE_SELF
                | WatchFlags::DELETE_SELF
                | WatchFlags::DONT_FOLLOW;
            if directory {
                changes |= WatchFlags::CREATE
                    | WatchFlags::DELETE
                    | WatchFlags::MOVED_FROM
                    | WatchFlags::MOVED_TO;
            }
            add_watch(&self.0, path, changes)
                .wrap_err_with(|| format!("cannot observe release input {}", path.display()))?;
            Ok(())
        }

        pub(super) fn start(
            root: &Path,
            trees: &[std::path::PathBuf],
            leaves: &[&str],
        ) -> Result<Self> {
            let observed = Self::root(root)?;
            for &leaf in leaves {
                observed.entry(&root.join(leaf), false)?;
            }
            for tree in trees {
                for entry in walkdir::WalkDir::new(tree).follow_links(false) {
                    let entry = entry?;
                    if entry.file_type().is_file() || entry.file_type().is_dir() {
                        observed.entry(entry.path(), entry.file_type().is_dir())?;
                    }
                }
            }
            Ok(observed)
        }

        pub(super) fn check(&self) -> Result<()> {
            // Never drain the descriptor. Changes and queue overflow both
            // remain visible even when several workers check concurrently.
            let ready = poll(
                &mut [PollFd::new(&self.0, PollFlags::IN)],
                Some(&Timespec::default()),
            )?;
            ensure!(
                ready == 0,
                "generated release inputs changed during native build"
            );
            Ok(())
        }
    }
}
