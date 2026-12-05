use facet::Facet;

/// Completed video artifact and the capture counters that produced it.
#[derive(Facet, Debug, Clone, PartialEq, Eq)]
pub struct WindowVideoCaptureReceipt {
    pub output_path: String,
    pub window_title: String,
    pub pid: u32,
    pub hwnd: isize,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub frames_captured: u64,
    pub frames_written: u64,
    pub duration_ms: u64,
    pub bytes: u64,
    pub sha256: String,
}
