use super::capture_options::is_supported_output;
use eyre::Context as _;
use std::fs;
use std::io::Read as _;
use std::io::Write as _;
use std::path::Path;
use std::process::Child;
use std::process::ChildStdin;
use std::process::Command;
use std::process::Stdio;
use std::thread;
use std::thread::JoinHandle;

/// `FFmpeg`'s raw BGRA stdin encoder with bounded, joined stderr capture.
#[derive(Debug)]
pub struct FfmpegVideoPipe {
    child: Child,
    stdin: Option<ChildStdin>,
    stderr_thread: Option<JoinHandle<eyre::Result<String>>>,
    frame_bytes: usize,
}

impl FfmpegVideoPipe {
    /// Start an H.264 encoder for a fixed frame geometry.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid geometry, output extension, directory
    /// creation, or `FFmpeg` startup.
    pub fn spawn(
        output_path: &Path,
        ffmpeg_path: Option<&Path>,
        width: u32,
        height: u32,
        fps: u32,
    ) -> eyre::Result<Self> {
        eyre::ensure!(
            width >= 2 && height >= 2,
            "video dimensions must be non-zero"
        );
        eyre::ensure!(
            width.is_multiple_of(2) && height.is_multiple_of(2),
            "video dimensions must be even"
        );
        eyre::ensure!(
            (1..=120).contains(&fps),
            "video fps must be between 1 and 120"
        );
        eyre::ensure!(
            is_supported_output(output_path),
            "video output path must end in .mp4 or .mkv: {}",
            output_path.display()
        );
        let frame_bytes = usize::try_from(width)?
            .checked_mul(usize::try_from(height)?)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(|| eyre::eyre!("video frame size overflow"))?;
        if let Some(parent) = output_path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).wrap_err_with(|| {
                format!(
                    "Failed to create video output directory {}",
                    parent.display()
                )
            })?;
        }
        let mut command = Command::new(ffmpeg_path.unwrap_or_else(|| Path::new("ffmpeg")));
        command
            .arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-y")
            .arg("-f")
            .arg("rawvideo")
            .arg("-pix_fmt")
            .arg("bgra")
            .arg("-s")
            .arg(format!("{width}x{height}"))
            .arg("-r")
            .arg(fps.to_string())
            .arg("-i")
            .arg("-")
            .arg("-c:v")
            .arg("libx264")
            .arg("-preset")
            .arg("fast")
            .arg("-crf")
            .arg("18")
            .arg("-pix_fmt")
            .arg("yuv420p");
        if output_path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("mp4"))
        {
            command.arg("-movflags").arg("+faststart");
        }
        let mut child = command
            .arg(output_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .wrap_err_with(|| format!("Failed to start FFmpeg for {}", output_path.display()))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| eyre::eyre!("Failed to capture FFmpeg stdin"))?;
        let mut stderr = child
            .stderr
            .take()
            .ok_or_else(|| eyre::eyre!("Failed to capture FFmpeg stderr"))?;
        let stderr_thread = thread::Builder::new()
            .name("sfm-ffmpeg-stderr".to_owned())
            .spawn(move || {
                let mut bytes = Vec::new();
                stderr
                    .read_to_end(&mut bytes)
                    .wrap_err("Failed to read FFmpeg stderr")?;
                Ok(String::from_utf8_lossy(&bytes).into_owned())
            })
            .wrap_err("Failed to start FFmpeg stderr reader")?;
        Ok(Self {
            child,
            stdin: Some(stdin),
            stderr_thread: Some(stderr_thread),
            frame_bytes,
        })
    }

    /// Write exactly one fixed-size BGRA frame.
    ///
    /// # Errors
    ///
    /// Returns an error for the wrong frame size or a failed pipe write.
    pub fn write_frame(&mut self, bgra: &[u8]) -> eyre::Result<()> {
        eyre::ensure!(
            bgra.len() == self.frame_bytes,
            "BGRA frame has {} bytes; expected {}",
            bgra.len(),
            self.frame_bytes
        );
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| eyre::eyre!("FFmpeg stdin is already closed"))?;
        stdin
            .write_all(bgra)
            .wrap_err("Failed to write a raw frame to FFmpeg")
    }

    /// Close stdin, wait for the encoder, and surface its diagnostics on failure.
    ///
    /// # Errors
    ///
    /// Returns an error if waiting, stderr collection, or encoding fails.
    pub fn finish(mut self) -> eyre::Result<()> {
        drop(self.stdin.take());
        let status = self.child.wait().wrap_err("Failed to wait for FFmpeg");
        let stderr = self.join_stderr();
        let status = status?;
        let stderr = stderr?;
        eyre::ensure!(
            status.success(),
            "FFmpeg exited with {status}: {}",
            stderr.trim()
        );
        Ok(())
    }

    fn join_stderr(&mut self) -> eyre::Result<String> {
        let thread = self
            .stderr_thread
            .take()
            .ok_or_else(|| eyre::eyre!("FFmpeg stderr reader is already joined"))?;
        thread
            .join()
            .map_err(|_panic| eyre::eyre!("FFmpeg stderr reader panicked"))?
    }
}
