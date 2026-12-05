mod capture_options;
mod capture_receipt;
mod capture_target;
mod crop_box;
#[cfg(windows)]
mod discovered_window;
mod ffmpeg_pipe;
mod frame_geometry;
#[cfg(windows)]
mod latest_frame;
mod running_window_video_capture;
#[cfg(test)]
mod tests;
#[cfg(not(windows))]
mod unsupported;
#[cfg(windows)]
mod wgc_frame_state;
#[cfg(windows)]
mod windows_wgc;
#[cfg(windows)]
mod winrt_apartment;

pub use capture_options::WindowVideoCaptureOptions;
pub use capture_receipt::WindowVideoCaptureReceipt;
pub use capture_target::WindowCaptureTarget;
pub use crop_box::CropBox;
#[cfg(windows)]
pub(crate) use discovered_window::DiscoveredWindow;
pub use ffmpeg_pipe::FfmpegVideoPipe;
pub use frame_geometry::compute_client_crop_box;
pub use frame_geometry::copy_strided_bgra;
pub use frame_geometry::even_dimension;
pub use frame_geometry::fit_frame_into_canvas;
#[cfg(windows)]
pub(crate) use latest_frame::LatestFrame;
pub use running_window_video_capture::RunningWindowVideoCapture;
#[cfg(not(windows))]
pub use unsupported::capture_window_video;
#[cfg(not(windows))]
pub(crate) use unsupported::capture_window_video_with_stop;
#[cfg(windows)]
pub(crate) use wgc_frame_state::WgcFrameState;
#[cfg(windows)]
pub use windows_wgc::capture_window_video;
#[cfg(windows)]
pub(crate) use windows_wgc::capture_window_video_with_stop;
#[cfg(windows)]
pub(crate) use winrt_apartment::WinrtApartment;
