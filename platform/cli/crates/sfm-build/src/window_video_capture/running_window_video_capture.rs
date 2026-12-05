use super::WindowCaptureTarget;
use super::WindowVideoCaptureOptions;
use super::WindowVideoCaptureReceipt;
use super::capture_window_video_with_stop;
use eyre::Context as _;
use sfm_core::cancellation::CancellationToken;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::thread;
use std::thread::JoinHandle;

/// A background capture whose owner decides when to finalize the video.
#[derive(Debug)]
pub struct RunningWindowVideoCapture {
    stop_signal: Arc<AtomicBool>,
    worker: Option<JoinHandle<eyre::Result<WindowVideoCaptureReceipt>>>,
}

impl RunningWindowVideoCapture {
    /// Spawn a background recorder for a process or title target.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid options or if the capture thread cannot start.
    pub fn start(
        target: WindowCaptureTarget,
        options: WindowVideoCaptureOptions,
        cancellation: CancellationToken,
    ) -> eyre::Result<Self> {
        options.validate()?;
        let stop_signal = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop_signal);
        let worker = thread::Builder::new()
            .name("sfm-window-video-capture".to_owned())
            .spawn(move || {
                capture_window_video_with_stop(
                    &target,
                    &options,
                    &cancellation,
                    worker_stop.as_ref(),
                )
            })
            .wrap_err("Failed to start window video capture thread")?;
        Ok(Self {
            stop_signal,
            worker: Some(worker),
        })
    }

    /// Request a clean stop, close the encoder, and return the completed receipt.
    ///
    /// # Errors
    ///
    /// Returns any capture, encoder, hashing, or worker failure.
    pub fn stop_and_finish(mut self) -> eyre::Result<WindowVideoCaptureReceipt> {
        self.stop_signal.store(true, Ordering::Release);
        let worker = self
            .worker
            .take()
            .ok_or_else(|| eyre::eyre!("window video capture worker is already joined"))?;
        worker
            .join()
            .map_err(|_panic| eyre::eyre!("window video capture thread panicked"))?
    }
}

impl Drop for RunningWindowVideoCapture {
    fn drop(&mut self) {
        self.stop_signal.store(true, Ordering::Release);
    }
}
