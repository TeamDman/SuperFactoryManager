use super::FfmpegVideoPipe;
use super::WindowVideoCaptureOptions;
use super::compute_client_crop_box;
use super::copy_strided_bgra;
use super::even_dimension;
use super::fit_frame_into_canvas;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;

#[test]
fn even_dimensions_round_down_and_reject_tiny_values() {
    assert_eq!(even_dimension(0), None);
    assert_eq!(even_dimension(1), None);
    assert_eq!(even_dimension(2), Some(2));
    assert_eq!(even_dimension(3), Some(2));
    assert_eq!(even_dimension(4), Some(4));
    assert_eq!(even_dimension(u32::MAX), Some(u32::MAX - 1));
}

#[test]
fn client_crop_clamps_to_frame_and_makes_dimensions_even() {
    let crop = compute_client_crop_box(100, 80, 10, 20, 15, 25, 101, 81).unwrap();
    assert_eq!((crop.left, crop.top), (5, 5));
    assert_eq!((crop.width(), crop.height()), (94, 74));
    assert_eq!((crop.right, crop.bottom), (99, 79));

    let clamped = compute_client_crop_box(20, 20, 100, 100, 90, 90, 30, 30).unwrap();
    assert_eq!((clamped.left, clamped.top), (0, 0));
    assert_eq!((clamped.width(), clamped.height()), (20, 20));
    assert!(compute_client_crop_box(20, 20, 0, 0, 20, 0, 2, 2).is_none());
    assert!(compute_client_crop_box(20, 20, 0, 0, 0, 0, 1, 2).is_none());
}

#[test]
fn strided_bgra_copy_removes_only_row_padding() {
    let src = [
        1, 2, 3, 4, 5, 6, 7, 8, 99, 99, 99, 99, 9, 10, 11, 12, 13, 14, 15, 16, 88, 88, 88, 88,
    ];
    let mut dst = vec![77];
    copy_strided_bgra(&src, 12, 2, 2, &mut dst);
    assert_eq!(dst, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]);

    copy_strided_bgra(&src, 7, 2, 2, &mut dst);
    assert_eq!(dst, [] as [u8; 0]);
}

#[test]
fn canvas_fit_crops_and_zero_pads_without_changing_row_layout() {
    let src: Vec<u8> = (0..24).collect();
    let mut cropped = vec![99; 8];
    fit_frame_into_canvas(&src, 3, 2, 2, 1, &mut cropped);
    assert_eq!(cropped, (0..8).collect::<Vec<u8>>());

    let small: Vec<u8> = (1..=8).collect();
    let mut padded = vec![99; 24];
    fit_frame_into_canvas(&small, 2, 1, 3, 2, &mut padded);
    assert_eq!(
        padded,
        [
            1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ]
    );
}

#[test]
fn capture_options_validate_extensions_and_fps() {
    let mut options = WindowVideoCaptureOptions {
        output_path: PathBuf::from("capture.MP4"),
        ..Default::default()
    };
    options.validate().unwrap();
    options.output_path = PathBuf::from("capture.mKv");
    options.validate().unwrap();
    options.output_path = PathBuf::from("capture.avi");
    assert!(options.validate().is_err());
    options.output_path = PathBuf::from("capture.mp4");
    options.fps = 0;
    assert!(options.validate().is_err());
    options.fps = 121;
    assert!(options.validate().is_err());
    options.fps = 120;
    options.validate().unwrap();
}

#[test]
fn ffmpeg_pipe_writes_an_iso_bmff_video_when_available() -> eyre::Result<()> {
    match Command::new("ffmpeg")
        .arg("-version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        Ok(status) => assert!(status.success(), "ffmpeg -version failed: {status}"),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.into()),
    }

    let temporary = tempfile::tempdir()?;
    let output_path = temporary.path().join("nested/synthetic.mp4");
    let options = WindowVideoCaptureOptions {
        output_path: output_path.clone(),
        ..Default::default()
    };
    let mut pipe = FfmpegVideoPipe::spawn(
        &options.output_path,
        options.ffmpeg_path.as_deref(),
        64,
        64,
        options.fps,
    )?;
    for frame_index in 0..15_u8 {
        let mut frame = vec![0_u8; 64 * 64 * 4];
        for pixel in frame.as_chunks_mut::<4>().0 {
            pixel.copy_from_slice(&[frame_index, 80, 160, 255]);
        }
        pipe.write_frame(&frame)?;
    }
    pipe.finish()?;

    let bytes = fs::read(&output_path)?;
    assert_ne!(bytes, [] as [u8; 0]);
    assert!(bytes.len() >= 8);
    assert_eq!(&bytes[4..8], b"ftyp");
    Ok(())
}
