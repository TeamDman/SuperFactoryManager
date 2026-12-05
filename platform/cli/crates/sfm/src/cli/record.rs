//! Standalone native window video recording.

use crate::cli::output::CliOutput;
use eyre::Context as _;
use facet::Facet;
use figue as args;
use sfm_build::window_video_capture::WindowCaptureTarget;
use sfm_build::window_video_capture::WindowVideoCaptureOptions;
use sfm_build::window_video_capture::capture_window_video;
use sfm_core::cancellation::CancellationToken;
use sfm_core::paths::InvocationDirectory;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

/// Arguments for recording live windows to video files.
#[derive(Debug, Facet)]
pub struct RecordArgs {
    /// Recording subcommand.
    #[facet(args::subcommand)]
    pub command: RecordCommand,
}

/// Native window recording commands.
#[derive(Debug, Facet)]
#[repr(u8)]
pub enum RecordCommand {
    /// Record a live window to an MP4 or MKV video file.
    Window(RecordWindowArgs),
}

/// Arguments for recording one window selected by process ID or title.
#[derive(Debug, Facet)]
pub struct RecordWindowArgs {
    /// Process ID owning the window to record.
    #[facet(default, args::named)]
    pub pid: Option<u32>,
    /// Case-sensitive fragment of the title of the window to record.
    #[facet(default, args::named)]
    pub title: Option<String>,
    /// Video output path ending in .mp4 or .mkv.
    #[facet(args::named)]
    pub output: PathBuf,
    /// Frames per second written to the encoder, from 1 through 120.
    #[facet(default = 30, args::named)]
    pub fps: u32,
    /// Maximum recording duration such as 10s or 1m; records until the window closes when omitted.
    #[facet(default, args::named)]
    pub duration: Option<String>,
    /// Crop to the window client area (the default). Use --no-client-area for the full window frame.
    #[facet(default = true, args::named)]
    pub client_area: bool,
    /// Include the mouse cursor in the recording.
    #[facet(default, args::named)]
    pub cursor: bool,
    /// How long to wait for a matching visible window before failing.
    #[facet(default = "30s", args::named)]
    pub wait_timeout: String,
}

impl RecordArgs {
    /// # Errors
    ///
    /// Returns an error if the selected recording command fails.
    pub fn invoke(
        self,
        cancellation_token: &CancellationToken,
        invocation_dir: &Path,
    ) -> eyre::Result<CliOutput> {
        match self.command {
            RecordCommand::Window(args) => args.invoke(cancellation_token, invocation_dir),
        }
    }
}

impl RecordWindowArgs {
    /// # Errors
    ///
    /// Returns an error for ambiguous targets, invalid output or duration options,
    /// missing windows, or failed capture and encoding.
    pub fn invoke(
        self,
        cancellation_token: &CancellationToken,
        invocation_dir: &Path,
    ) -> eyre::Result<CliOutput> {
        let target = match (self.pid, self.title) {
            (Some(pid), None) => WindowCaptureTarget::Pid(pid),
            (None, Some(title)) => WindowCaptureTarget::TitleContains(title),
            _ => {
                eyre::bail!("sfm record window requires exactly one of --pid or --title");
            }
        };
        let directory = InvocationDirectory::new(invocation_dir)?;
        let options = WindowVideoCaptureOptions {
            output_path: directory.resolve(&self.output)?,
            fps: self.fps,
            client_area: self.client_area,
            capture_cursor: self.cursor,
            max_duration: self.duration.as_deref().map(parse_duration).transpose()?,
            wait_for_window_timeout: parse_duration(&self.wait_timeout)?,
            ffmpeg_path: None,
        };
        Ok(CliOutput::facet(capture_window_video(
            &target,
            &options,
            cancellation_token,
        )?))
    }
}

fn parse_duration(value: &str) -> eyre::Result<Duration> {
    humantime::parse_duration(value)
        .wrap_err_with(|| format!("Invalid duration {value:?}; expected values like 10s or 1m"))
}

#[cfg(test)]
mod tests {
    use super::RecordCommand;
    use crate::cli::Cli;
    use crate::cli::Command;
    use std::path::PathBuf;

    #[test]
    fn record_window_parses_target_capture_and_defaults() {
        let cli = figue::from_slice::<Cli>(&[
            "record",
            "window",
            "--pid",
            "42",
            "--output",
            "capture.mp4",
            "--fps",
            "60",
            "--duration",
            "5s",
            "--no-client-area",
            "--cursor",
        ])
        .into_result()
        .unwrap()
        .get_silent();
        let Command::Record(args) = cli.command else {
            panic!("expected record command");
        };
        let RecordCommand::Window(window) = args.command;
        assert_eq!(window.pid, Some(42));
        assert_eq!(window.title, None);
        assert_eq!(window.output, PathBuf::from("capture.mp4"));
        assert_eq!(window.fps, 60);
        assert_eq!(window.duration.as_deref(), Some("5s"));
        assert!(!window.client_area);
        assert!(window.cursor);
        assert_eq!(window.wait_timeout, "30s");
    }
}
