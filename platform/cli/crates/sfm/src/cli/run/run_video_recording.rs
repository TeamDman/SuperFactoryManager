use facet::Facet;
use figue as args;
use sfm_build::window_video_capture::WindowVideoCaptureOptions;
use std::path::PathBuf;

/// Shared window-recording flags for commands that launch a client process.
#[derive(Clone, Debug, Default, Facet)]
pub struct RunVideoRecordingArgs {
    /// Record the launched window to this .mp4 or .mkv file.
    #[facet(default, args::named)]
    pub record_video: Option<PathBuf>,
    /// Recording frame rate, 1 through 120; defaults to 30.
    #[facet(default, args::named)]
    pub record_fps: Option<u32>,
    /// Include the mouse cursor in the recording.
    #[facet(default, args::named)]
    pub record_cursor: bool,
}

impl RunVideoRecordingArgs {
    /// Build validated capture options, rejecting tuning flags without an output.
    ///
    /// # Errors
    ///
    /// Returns an error when recording tuning flags are supplied without
    /// `--record-video`, or when the output path or frame rate is invalid.
    pub fn into_options(self) -> eyre::Result<Option<WindowVideoCaptureOptions>> {
        let Some(output_path) = self.record_video else {
            eyre::ensure!(
                self.record_fps.is_none() && !self.record_cursor,
                "--record-fps and --record-cursor require --record-video"
            );
            return Ok(None);
        };
        let options = WindowVideoCaptureOptions {
            output_path,
            fps: self.record_fps.unwrap_or(30),
            capture_cursor: self.record_cursor,
            ..WindowVideoCaptureOptions::default()
        };
        options.validate()?;
        Ok(Some(options))
    }
}

#[cfg(test)]
mod tests {
    use super::RunVideoRecordingArgs;
    use std::path::PathBuf;

    #[test]
    fn recording_flags_require_an_output_and_valid_geometry() {
        assert!(
            RunVideoRecordingArgs::default()
                .into_options()
                .unwrap()
                .is_none()
        );
        for args in [
            RunVideoRecordingArgs {
                record_fps: Some(60),
                ..RunVideoRecordingArgs::default()
            },
            RunVideoRecordingArgs {
                record_cursor: true,
                ..RunVideoRecordingArgs::default()
            },
        ] {
            let _ = args.into_options().unwrap_err();
        }
        let options = RunVideoRecordingArgs {
            record_video: Some(PathBuf::from("capture.mkv")),
            record_fps: Some(60),
            record_cursor: true,
        }
        .into_options()
        .unwrap()
        .unwrap();
        assert_eq!(options.fps, 60);
        assert!(options.capture_cursor);
        let _ = RunVideoRecordingArgs {
            record_video: Some(PathBuf::from("capture.avi")),
            ..RunVideoRecordingArgs::default()
        }
        .into_options()
        .unwrap_err();
    }
}
