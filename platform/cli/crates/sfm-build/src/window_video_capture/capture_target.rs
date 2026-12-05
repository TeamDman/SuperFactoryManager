/// Identifies a top-level window to record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WindowCaptureTarget {
    /// Match a window owned by this process ID.
    Pid(u32),
    /// Match a window whose title contains this case-sensitive fragment.
    TitleContains(String),
}
