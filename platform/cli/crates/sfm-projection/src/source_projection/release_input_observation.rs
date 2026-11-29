//! A native build passes generated project paths to Java tools. Observe their
//! source namespaces before reading any bytes and keep that observation alive
//! through publication. An event invalidates the entire invocation, including
//! edits that restore the original size, timestamp or contents.

use eyre::Result;
use std::path::Path;

#[derive(Debug)]
pub struct ReleaseInputObservation(platform::Observation);

impl ReleaseInputObservation {
    /// Register each tree entry before reading it or descending into it.
    ///
    /// # Errors
    /// Fails if the source tree cannot be observed.
    pub fn begin_tree(root: &Path) -> Result<Self> {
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
    ///
    /// # Errors
    /// Fails if the held output tree cannot be observed.
    pub fn begin_held_output_tree(root: &Path) -> Result<Self> {
        Ok(Self(platform::Observation::held_output_tree(root)?))
    }

    #[cfg(target_os = "linux")]
    pub fn entry(&self, path: &Path, directory: bool) -> Result<()> {
        self.0.entry(path, directory)
    }

    ///
    /// # Errors
    /// Fails if a watched input has changed or observation is no longer valid.
    pub fn check(&self) -> Result<()> {
        self.0.check()
    }
}

#[cfg(windows)]
mod platform {
    use super::Path;
    use super::Result;
    use crate::source_projection::checked_path::checked_directory;
    use crate::source_projection::checked_path::is_reparse;
    use eyre::WrapErr as _;
    use eyre::ensure;
    use std::fs::File;
    use std::fs::OpenOptions;
    use std::io;
    use std::os::windows::ffi::OsStrExt as _;
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::path::PathBuf;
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

    // SAFETY: Win32 notification handles can be waited on and closed by any thread.
    unsafe impl Send for ChangeNotification {}
    // SAFETY: Shared access only waits on the notification, and its owner closes
    // the handle after all borrows have ended.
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
        _directory_leases: Vec<File>,
    }

    impl Observation {
        pub(super) fn start(root: &Path, trees: &[PathBuf], _leaves: &[&str]) -> Result<Self> {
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
            trees: &[PathBuf],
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
                _directory_leases: leases,
            })
        }

        pub(super) fn check(&self) -> Result<()> {
            for watch in &self.notifications {
                // SAFETY: the owner keeps the notification live. Never rearm
                // it, so a change remains visible to all subsequent consumers.
                let status = unsafe { WaitForSingleObject(watch.0, 0) };
                if status == WAIT_FAILED {
                    return Err(io::Error::last_os_error().into());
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
