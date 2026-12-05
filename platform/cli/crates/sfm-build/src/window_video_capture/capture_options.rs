use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

/// Inputs for one Windows Graphics Capture recording.
#[derive(Clone, Debug)]
pub struct WindowVideoCaptureOptions {
    pub output_path: PathBuf,
    pub fps: u32,
    pub client_area: bool,
    pub capture_cursor: bool,
    pub max_duration: Option<Duration>,
    pub wait_for_window_timeout: Duration,
    pub ffmpeg_path: Option<PathBuf>,
}

impl WindowVideoCaptureOptions {
    /// Validate constraints shared by standalone and process-integrated recording.
    ///
    /// # Errors
    ///
    /// Returns an error for a non-MP4/MKV output or an unsupported frame rate.
    pub fn validate(&self) -> eyre::Result<()> {
        eyre::ensure!(
            is_supported_output(&self.output_path),
            "video output path must end in .mp4 or .mkv: {}",
            self.output_path.display()
        );
        eyre::ensure!(
            (1..=120).contains(&self.fps),
            "video capture fps must be between 1 and 120; got {}",
            self.fps
        );
        Ok(())
    }

    #[must_use]
    pub fn new(output_path: PathBuf) -> Self {
        Self {
            output_path,
            ..Self::default()
        }
    }
}

impl Default for WindowVideoCaptureOptions {
    fn default() -> Self {
        Self {
            output_path: PathBuf::new(),
            fps: 30,
            client_area: true,
            capture_cursor: false,
            max_duration: None,
            wait_for_window_timeout: Duration::from_secs(30),
            ffmpeg_path: None,
        }
    }
}

#[must_use]
pub(crate) fn is_supported_output(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("mp4") || extension.eq_ignore_ascii_case("mkv")
        })
}
