use super::DiscoveredWindow;
use super::FfmpegVideoPipe;
use super::LatestFrame;
use super::WgcFrameState;
use super::WindowCaptureTarget;
use super::WindowVideoCaptureOptions;
use super::WindowVideoCaptureReceipt;
use super::WinrtApartment;
use super::fit_frame_into_canvas;
use eyre::Context as _;
use sfm_core::cancellation::CancellationToken;
use sfm_core::hash::ContentDigest256;
use sfm_core::hash::ContentDigest256Algorithm;
use sha2::Digest as _;
use sha2::Sha256;
use std::fs;
use std::io::Read as _;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use std::time::Instant;
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::Direct3D11CaptureFramePool;
use windows::Graphics::Capture::GraphicsCaptureItem;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Foundation::GetLastError;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Foundation::HWND;
use windows::Win32::Foundation::LPARAM;
use windows::Win32::Foundation::RECT;
use windows::Win32::Foundation::SetLastError;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::D3D11_CREATE_DEVICE_BGRA_SUPPORT;
use windows::Win32::Graphics::Direct3D11::D3D11_SDK_VERSION;
use windows::Win32::Graphics::Direct3D11::D3D11CreateDevice;
use windows::Win32::Graphics::Direct3D11::ID3D11Device;
use windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::EnumWindows;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW;
use windows::Win32::UI::WindowsAndMessaging::GetWindowTextW;
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
use windows::Win32::UI::WindowsAndMessaging::IsIconic;
use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
use windows::core::BOOL;
use windows::core::IInspectable;
use windows::core::Interface as _;
use windows::core::Ref;
use windows::core::factory;

const WINDOW_POLL_INTERVAL: Duration = Duration::from_millis(100);
const STOP_POLL_INTERVAL: Duration = Duration::from_millis(25);
const MIN_WINDOW_DIMENSION: u32 = 64;

/// Record a window until its duration, closure, cancellation, or stop condition ends capture.
///
/// # Errors
///
/// Returns an error when discovery, WGC, D3D11 readback, or `FFmpeg` encoding fails.
pub fn capture_window_video(
    target: &WindowCaptureTarget,
    options: &WindowVideoCaptureOptions,
    cancellation: &CancellationToken,
) -> eyre::Result<WindowVideoCaptureReceipt> {
    let stop_signal = AtomicBool::new(false);
    capture_window_video_with_stop(target, options, cancellation, &stop_signal)
}

struct WindowSearch<'a> {
    target: &'a WindowCaptureTarget,
    candidates: Vec<DiscoveredWindow>,
}

struct D3dDevices {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    direct3d_device: IDirect3DDevice,
}

pub(crate) fn capture_window_video_with_stop(
    target: &WindowCaptureTarget,
    options: &WindowVideoCaptureOptions,
    cancellation: &CancellationToken,
    stop_signal: &AtomicBool,
) -> eyre::Result<WindowVideoCaptureReceipt> {
    options.validate()?;
    cancellation.bail_if_cancelled()?;
    let _winrt = WinrtApartment::initialize()?;
    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
        .wrap_err("cannot acquire GraphicsCaptureItem interop factory")?;
    let (window, item, item_size) =
        wait_for_capture_item(target, options, cancellation, stop_signal, &interop)?;
    let devices = create_d3d_devices()?;
    let frame_pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &devices.direct3d_device,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        2,
        item_size,
    )
    .wrap_err("cannot create free-threaded WGC frame pool")?;
    let session = frame_pool
        .CreateCaptureSession(&item)
        .wrap_err("cannot create WGC capture session")?;
    if let Err(error) = session.SetIsCursorCaptureEnabled(options.capture_cursor) {
        tracing::debug!(%error, "WGC cursor capture setting is unavailable");
    }
    if let Err(error) = session.SetIsBorderRequired(false) {
        tracing::debug!(%error, "WGC border setting is unavailable");
    }
    let state = WgcFrameState::new(
        window.hwnd,
        options.client_area,
        devices.direct3d_device,
        devices.device,
        devices.context,
        item_size,
    );
    let closed_flag = state.closed_flag();
    let closed_token = item.Closed(&TypedEventHandler::new(
        move |_sender: Ref<'_, GraphicsCaptureItem>, _args: Ref<'_, IInspectable>| {
            closed_flag.store(true, Ordering::Release);
            Ok(())
        },
    ))?;
    let frame_pending = Arc::new(AtomicBool::new(false));
    let frame_pending_handler = Arc::clone(&frame_pending);
    let frame_token = frame_pool.FrameArrived(&TypedEventHandler::new(
        move |_sender: Ref<'_, Direct3D11CaptureFramePool>, _args: Ref<'_, IInspectable>| {
            frame_pending_handler.store(true, Ordering::Release);
            Ok(())
        },
    ))?;
    session
        .StartCapture()
        .wrap_err("cannot start WGC capture")?;

    let encoded = prepare_and_pace_encoder(
        &window,
        options,
        cancellation,
        stop_signal,
        &state,
        &frame_pool,
        &frame_pending,
    );
    let session_close = session.Close();
    let pool_close = frame_pool.Close();
    drop(item.RemoveClosed(closed_token));
    drop(frame_pool.RemoveFrameArrived(frame_token));
    let (pipe, frames_written, duration, output_dimensions) = encoded?;
    let finish_result = pipe.finish();
    session_close.wrap_err("cannot close WGC capture session")?;
    pool_close.wrap_err("cannot close WGC frame pool")?;
    finish_result?;
    create_receipt(
        &window,
        options,
        state.frames_captured(),
        frames_written,
        duration,
        output_dimensions,
    )
}

fn prepare_and_pace_encoder(
    window: &DiscoveredWindow,
    options: &WindowVideoCaptureOptions,
    cancellation: &CancellationToken,
    stop_signal: &AtomicBool,
    state: &WgcFrameState,
    frame_pool: &Direct3D11CaptureFramePool,
    frame_pending: &AtomicBool,
) -> eyre::Result<(FfmpegVideoPipe, u64, Duration, (u32, u32))> {
    let first = wait_for_first_frame(
        options,
        cancellation,
        stop_signal,
        state,
        frame_pool,
        frame_pending,
    )?;
    let width = first.width;
    let height = first.height;
    let canvas_len = frame_buffer_len(width, height)?;
    let mut canvas = vec![0_u8; canvas_len];
    let mut pipe = FfmpegVideoPipe::spawn(
        &options.output_path,
        options.ffmpeg_path.as_deref(),
        width,
        height,
        options.fps,
    )?;
    let started = Instant::now();
    let interval = Duration::from_secs_f64(1.0 / f64::from(options.fps));
    let mut next_deadline = started;
    let mut frames_written = 0_u64;
    loop {
        if should_stop(
            cancellation,
            stop_signal,
            state,
            options.max_duration,
            started,
        ) {
            break;
        }
        state.check_failure()?;
        sleep_until(next_deadline, cancellation, stop_signal, state);
        if should_stop(
            cancellation,
            stop_signal,
            state,
            options.max_duration,
            started,
        ) {
            break;
        }
        drain_pending_frame(state, frame_pool, frame_pending)?;
        let frame = state
            .latest_frame()
            .ok_or_else(|| eyre::eyre!("WGC latest frame disappeared"))?;
        fit_frame_into_canvas(
            &frame.bgra,
            frame.width,
            frame.height,
            width,
            height,
            &mut canvas,
        );
        pipe.write_frame(&canvas)?;
        frames_written = frames_written
            .checked_add(1)
            .ok_or_else(|| eyre::eyre!("encoded frame count overflowed"))?;
        next_deadline = next_deadline
            .checked_add(interval)
            .ok_or_else(|| eyre::eyre!("encoder deadline overflowed"))?;
    }
    tracing::debug!(
        pid = window.pid,
        width,
        height,
        frames_written,
        "window video encoder loop completed"
    );
    Ok((pipe, frames_written, started.elapsed(), (width, height)))
}

fn drain_pending_frame(
    state: &WgcFrameState,
    frame_pool: &Direct3D11CaptureFramePool,
    frame_pending: &AtomicBool,
) -> eyre::Result<()> {
    while frame_pending.swap(false, Ordering::AcqRel) {
        if let Err(error) = state.on_frame_arrived(frame_pool) {
            state.record_failure(&error);
            return Err(error);
        }
    }
    Ok(())
}

fn wait_for_first_frame(
    options: &WindowVideoCaptureOptions,
    cancellation: &CancellationToken,
    stop_signal: &AtomicBool,
    state: &WgcFrameState,
    frame_pool: &Direct3D11CaptureFramePool,
    frame_pending: &AtomicBool,
) -> eyre::Result<LatestFrame> {
    let started = Instant::now();
    loop {
        state.check_failure()?;
        drain_pending_frame(state, frame_pool, frame_pending)?;
        if let Some(frame) = state.latest_frame() {
            return Ok(frame);
        }
        if stop_signal.load(Ordering::Acquire) {
            eyre::bail!("window video capture stopped before its first frame");
        }
        cancellation.bail_if_cancelled()?;
        if state.is_closed() {
            eyre::bail!("captured window closed before its first frame");
        }
        let elapsed = started.elapsed();
        if elapsed >= options.wait_for_window_timeout {
            eyre::bail!(
                "timed out after {:?} waiting for the first captured frame",
                options.wait_for_window_timeout
            );
        }
        thread::sleep(
            WINDOW_POLL_INTERVAL.min(options.wait_for_window_timeout.saturating_sub(elapsed)),
        );
    }
}

fn should_stop(
    cancellation: &CancellationToken,
    stop_signal: &AtomicBool,
    state: &WgcFrameState,
    max_duration: Option<Duration>,
    started: Instant,
) -> bool {
    stop_signal.load(Ordering::Acquire)
        || state.is_closed()
        || cancellation.is_cancelled()
        || max_duration.is_some_and(|maximum| started.elapsed() >= maximum)
}

fn sleep_until(
    deadline: Instant,
    cancellation: &CancellationToken,
    stop_signal: &AtomicBool,
    state: &WgcFrameState,
) {
    loop {
        let now = Instant::now();
        if now >= deadline
            || stop_signal.load(Ordering::Acquire)
            || state.is_closed()
            || cancellation.is_cancelled()
        {
            return;
        }
        thread::sleep(STOP_POLL_INTERVAL.min(deadline.saturating_duration_since(now)));
    }
}

fn create_d3d_devices() -> eyre::Result<D3dDevices> {
    let (device, context) = match create_d3d_device(D3D_DRIVER_TYPE_HARDWARE) {
        Ok(devices) => devices,
        Err(hardware_error) => create_d3d_device(D3D_DRIVER_TYPE_WARP).wrap_err_with(|| {
            format!("hardware D3D11 device failed ({hardware_error:#}); WARP fallback failed")
        })?,
    };
    let dxgi = device
        .cast::<IDXGIDevice>()
        .wrap_err("cannot acquire DXGI device from D3D11 device")?;
    // SAFETY: dxgi is a live IDXGIDevice obtained from the D3D11 device created above.
    let inspectable = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }
        .wrap_err("cannot create WinRT Direct3D device from DXGI device")?;
    let direct3d_device = inspectable
        .cast::<IDirect3DDevice>()
        .wrap_err("WinRT Direct3D device has an unexpected interface")?;
    Ok(D3dDevices {
        device,
        context,
        direct3d_device,
    })
}

fn create_d3d_device(
    driver_type: D3D_DRIVER_TYPE,
) -> eyre::Result<(ID3D11Device, ID3D11DeviceContext)> {
    let mut device = None;
    let mut context = None;
    // SAFETY: No adapter or feature-level array is borrowed; all output pointers remain valid for the call.
    unsafe {
        D3D11CreateDevice(
            None,
            driver_type,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&raw mut device),
            None,
            Some(&raw mut context),
        )
    }
    .wrap_err_with(|| format!("cannot create D3D11 device with driver {driver_type:?}"))?;
    let device = device.ok_or_else(|| eyre::eyre!("D3D11 returned no device"))?;
    let context = context.ok_or_else(|| eyre::eyre!("D3D11 returned no immediate context"))?;
    Ok((device, context))
}

fn frame_buffer_len(width: u32, height: u32) -> eyre::Result<usize> {
    usize::try_from(width)?
        .checked_mul(4)
        .and_then(|row| row.checked_mul(usize::try_from(height).ok()?))
        .ok_or_else(|| eyre::eyre!("video frame dimensions overflow address space"))
}

fn wait_for_capture_item(
    target: &WindowCaptureTarget,
    options: &WindowVideoCaptureOptions,
    cancellation: &CancellationToken,
    stop_signal: &AtomicBool,
    interop: &IGraphicsCaptureItemInterop,
) -> eyre::Result<(DiscoveredWindow, GraphicsCaptureItem, SizeInt32)> {
    let started = Instant::now();
    let mut last_zero_window: Option<(DiscoveredWindow, SizeInt32)> = None;
    loop {
        if let Some(window) = find_best_window(target)? {
            // SAFETY: window.hwnd() is a live top-level window handle selected by EnumWindows, and
            // CreateForWindow only borrows it for the duration of this call.
            match unsafe { interop.CreateForWindow::<GraphicsCaptureItem>(window.hwnd()) } {
                Ok(item) => {
                    let item_size = item
                        .Size()
                        .wrap_err("cannot inspect WGC capture item size")?;
                    if item_size.Width > 0 && item_size.Height > 0 {
                        return Ok((window, item, item_size));
                    }
                    last_zero_window = Some((window, item_size));
                }
                Err(error) => {
                    tracing::debug!(
                        pid = window.pid,
                        hwnd = window.hwnd,
                        %error,
                        "WGC CreateForWindow failed while waiting for window surface; retrying"
                    );
                }
            }
        }
        if stop_signal.load(Ordering::Acquire) {
            if let Some((window, size)) = last_zero_window {
                eyre::bail!(
                    "WGC capture item stayed {}x{} for window '{}' (pid {}) until stop; Windows Graphics Capture requires a DWM-composited desktop session",
                    size.Width,
                    size.Height,
                    window.title,
                    window.pid
                );
            }
            eyre::bail!("window video capture stopped before a matching window appeared");
        }
        cancellation.bail_if_cancelled()?;
        let elapsed = started.elapsed();
        if elapsed >= options.wait_for_window_timeout {
            if let Some((window, size)) = last_zero_window {
                eyre::bail!(
                    "timed out after {:?} with WGC capture item staying {}x{} for window '{}' (pid {}); Windows Graphics Capture requires a DWM-composited desktop session",
                    options.wait_for_window_timeout,
                    size.Width,
                    size.Height,
                    window.title,
                    window.pid
                );
            }
            eyre::bail!(
                "timed out after {:?} waiting for a visible window matching {target:?}",
                options.wait_for_window_timeout
            );
        }
        thread::sleep(
            WINDOW_POLL_INTERVAL.min(options.wait_for_window_timeout.saturating_sub(elapsed)),
        );
    }
}

fn find_best_window(target: &WindowCaptureTarget) -> eyre::Result<Option<DiscoveredWindow>> {
    let mut search = WindowSearch {
        target,
        candidates: Vec::new(),
    };
    let search_pointer = &raw mut search;
    let lparam = LPARAM(isize::try_from(search_pointer.addr())?);
    // Clear any stale thread error first: on an empty desktop, EnumWindows returns FALSE
    // while leaving GetLastError() as ERROR_SUCCESS.
    // SAFETY: SetLastError only updates this thread's last-error slot.
    unsafe { SetLastError(ERROR_SUCCESS) };
    // SAFETY: search remains alive and exclusively borrowed for the synchronous EnumWindows traversal.
    let enum_result = unsafe { EnumWindows(Some(enum_window_callback), lparam) };
    if let Err(error) = enum_result {
        // SAFETY: GetLastError reads this thread's last-error slot set by EnumWindows.
        let last_error = unsafe { GetLastError() };
        if last_error != ERROR_SUCCESS {
            return Err(error).wrap_err("cannot enumerate top-level windows");
        }
    }
    Ok(search
        .candidates
        .into_iter()
        .max_by_key(DiscoveredWindow::client_area))
}

unsafe extern "system" fn enum_window_callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if lparam.0 == 0 {
        return BOOL(0);
    }
    // SAFETY: EnumWindows received this pointer from find_best_window and invokes callbacks synchronously.
    let search = unsafe { &mut *(lparam.0 as *mut WindowSearch<'_>) };
    if let Some(window) = inspect_window(hwnd, search.target) {
        search.candidates.push(window);
    }
    BOOL(1)
}

fn inspect_window(hwnd: HWND, target: &WindowCaptureTarget) -> Option<DiscoveredWindow> {
    // SAFETY: hwnd is supplied by EnumWindows for the duration of this synchronous callback.
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return None;
    }
    // SAFETY: hwnd is supplied by EnumWindows for the duration of this synchronous callback.
    if unsafe { IsIconic(hwnd) }.as_bool() {
        return None;
    }
    let mut pid = 0_u32;
    // SAFETY: hwnd is valid during enumeration and pid points to writable storage.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut pid)) };
    if matches!(target, WindowCaptureTarget::Pid(expected) if *expected != pid) {
        return None;
    }
    let title = window_title(hwnd);
    if matches!(target, WindowCaptureTarget::TitleContains(needle) if !title.contains(needle)) {
        return None;
    }
    let mut client = RECT::default();
    // SAFETY: hwnd is valid during enumeration and client points to writable RECT storage.
    if unsafe { GetClientRect(hwnd, &raw mut client) }.is_err() {
        return None;
    }
    let client_width = u32::try_from(client.right.checked_sub(client.left)?).ok()?;
    let client_height = u32::try_from(client.bottom.checked_sub(client.top)?).ok()?;
    if client_width < MIN_WINDOW_DIMENSION || client_height < MIN_WINDOW_DIMENSION {
        return None;
    }
    Some(DiscoveredWindow {
        hwnd: isize::try_from(hwnd.0.addr()).ok()?,
        title,
        pid,
        client_width,
        client_height,
    })
}

fn window_title(hwnd: HWND) -> String {
    // SAFETY: hwnd is valid for this synchronous inspection.
    let length = unsafe { GetWindowTextLengthW(hwnd) };
    if length <= 0 {
        return String::new();
    }
    let Ok(capacity) = usize::try_from(length).map(|length| length.saturating_add(1)) else {
        return String::new();
    };
    let mut buffer = vec![0_u16; capacity];
    // SAFETY: buffer has capacity for length + 1 UTF-16 code units and hwnd is valid.
    let copied = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    let Ok(copied) = usize::try_from(copied.max(0)) else {
        return String::new();
    };
    String::from_utf16_lossy(&buffer[..copied.min(buffer.len())])
}

fn create_receipt(
    window: &DiscoveredWindow,
    options: &WindowVideoCaptureOptions,
    frames_captured: u64,
    frames_written: u64,
    duration: Duration,
    output_dimensions: (u32, u32),
) -> eyre::Result<WindowVideoCaptureReceipt> {
    let (bytes, sha256) = hash_output(&options.output_path)?;
    let (width, height) = output_dimensions;
    Ok(WindowVideoCaptureReceipt {
        output_path: options.output_path.to_string_lossy().into_owned(),
        window_title: window.title.clone(),
        pid: window.pid,
        hwnd: window.hwnd,
        width,
        height,
        fps: options.fps,
        frames_captured,
        frames_written,
        duration_ms: u64::try_from(duration.as_millis()).unwrap_or(u64::MAX),
        bytes,
        sha256,
    })
}

fn hash_output(path: &Path) -> eyre::Result<(u64, String)> {
    let mut file = fs::File::open(path)
        .wrap_err_with(|| format!("cannot open completed video '{}'", path.display()))?;
    let bytes = file.metadata()?.len();
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = ContentDigest256 {
        value: hasher.finalize().into(),
        algorithm: ContentDigest256Algorithm::Sha256,
    };
    Ok((bytes, digest.hex()))
}
