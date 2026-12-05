use super::WindowCaptureTarget;
use super::WindowVideoCaptureOptions;
use super::WindowVideoCaptureReceipt;
use sfm_core::cancellation::CancellationToken;
use std::sync::atomic::AtomicBool;

/// Report that native Windows Graphics Capture is unavailable on this target.
///
/// # Errors
///
/// Always returns a platform-support error after validating the options.
pub fn capture_window_video(
    _target: &WindowCaptureTarget,
    options: &WindowVideoCaptureOptions,
    _cancellation: &CancellationToken,
) -> eyre::Result<WindowVideoCaptureReceipt> {
    options.validate()?;
    eyre::bail!("window video capture requires Windows Graphics Capture on Windows")
}

pub(crate) fn capture_window_video_with_stop(
    _target: &WindowCaptureTarget,
    options: &WindowVideoCaptureOptions,
    _cancellation: &CancellationToken,
    _stop_signal: &AtomicBool,
) -> eyre::Result<WindowVideoCaptureReceipt> {
    options.validate()?;
    eyre::bail!("window video capture requires Windows Graphics Capture on Windows")
}
