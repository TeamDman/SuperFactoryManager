use super::CropBox;
use super::LatestFrame;
use super::compute_client_crop_box;
use super::copy_strided_bgra;
use super::even_dimension;
use core::ffi::c_void;
use eyre::Context as _;
use std::slice;
use std::sync;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use windows::Graphics::Capture::Direct3D11CaptureFramePool;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::HWND;
use windows::Win32::Foundation::POINT;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::D3D11_BOX;
use windows::Win32::Graphics::Direct3D11::D3D11_CPU_ACCESS_READ;
use windows::Win32::Graphics::Direct3D11::D3D11_MAP_READ;
use windows::Win32::Graphics::Direct3D11::D3D11_MAPPED_SUBRESOURCE;
use windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC;
use windows::Win32::Graphics::Direct3D11::D3D11_USAGE_STAGING;
use windows::Win32::Graphics::Direct3D11::ID3D11Device;
use windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Dwm::DWMWA_EXTENDED_FRAME_BOUNDS;
use windows::Win32::Graphics::Dwm::DwmGetWindowAttribute;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::Win32::UI::WindowsAndMessaging::IsIconic;
use windows::core::Interface as _;

#[derive(Debug)]
pub(crate) struct WgcFrameState {
    hwnd: isize,
    client_area: bool,
    direct3d_device: IDirect3DDevice,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    latest_frame: Mutex<Option<LatestFrame>>,
    staging_texture: Mutex<Option<ID3D11Texture2D>>,
    last_content_size: Mutex<SizeInt32>,
    processing: Mutex<()>,
    failure: Mutex<Option<String>>,
    closed: Arc<AtomicBool>,
    frames_captured: AtomicU64,
}

impl WgcFrameState {
    pub(crate) fn new(
        hwnd: isize,
        client_area: bool,
        direct3d_device: IDirect3DDevice,
        device: ID3D11Device,
        context: ID3D11DeviceContext,
        initial_content_size: SizeInt32,
    ) -> Self {
        Self {
            hwnd,
            client_area,
            direct3d_device,
            device,
            context,
            latest_frame: Mutex::new(None),
            staging_texture: Mutex::new(None),
            last_content_size: Mutex::new(initial_content_size),
            processing: Mutex::new(()),
            failure: Mutex::new(None),
            closed: Arc::new(AtomicBool::new(false)),
            frames_captured: AtomicU64::new(0),
        }
    }

    /// Share only the closed flag with `WinRT` event handlers, which must be `Send`.
    pub(crate) fn closed_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.closed)
    }

    pub(crate) fn latest_frame(&self) -> Option<LatestFrame> {
        self.latest_frame
            .lock()
            .unwrap_or_else(sync::PoisonError::into_inner)
            .clone()
    }

    pub(crate) fn frames_captured(&self) -> u64 {
        self.frames_captured.load(Ordering::Acquire)
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    pub(crate) fn mark_closed(&self) {
        self.closed.store(true, Ordering::Release);
    }

    pub(crate) fn check_failure(&self) -> eyre::Result<()> {
        let failure = self
            .failure
            .lock()
            .unwrap_or_else(sync::PoisonError::into_inner)
            .clone();
        if let Some(failure) = failure {
            eyre::bail!(failure);
        }
        Ok(())
    }

    pub(crate) fn record_failure(&self, error: &eyre::Report) {
        let mut failure = self
            .failure
            .lock()
            .unwrap_or_else(sync::PoisonError::into_inner);
        if failure.is_none() {
            *failure = Some(format!("WGC frame callback failed: {error:#}"));
        }
        self.mark_closed();
    }

    pub(crate) fn on_frame_arrived(&self, sender: &Direct3D11CaptureFramePool) -> eyre::Result<()> {
        let _processing = self
            .processing
            .lock()
            .unwrap_or_else(sync::PoisonError::into_inner);
        let frame = sender.TryGetNextFrame()?;
        let content_size = frame.ContentSize()?;
        let surface = frame.Surface()?;
        let access = surface.cast::<IDirect3DDxgiInterfaceAccess>()?;
        // SAFETY: the capture surface exposes the D3D11 texture interface for the
        // lifetime of this frame, and the returned COM interface owns its reference.
        let source_texture = unsafe { access.GetInterface::<ID3D11Texture2D>() }?;
        let mut source_desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: source_desc points to writable storage of the exact required type.
        unsafe { source_texture.GetDesc(&raw mut source_desc) };
        eyre::ensure!(
            source_desc.Format == DXGI_FORMAT_B8G8R8A8_UNORM,
            "unexpected WGC pixel format {:?}",
            source_desc.Format
        );
        let Some(crop) = self.crop_box(source_desc.Width, source_desc.Height)? else {
            self.recreate_if_needed(sender, content_size)?;
            frame.Close()?;
            return Ok(());
        };
        self.copy_cropped_frame(&source_texture, crop)?;
        self.frames_captured.fetch_add(1, Ordering::AcqRel);
        self.recreate_if_needed(sender, content_size)?;
        frame.Close()?;
        Ok(())
    }

    fn crop_box(&self, frame_width: u32, frame_height: u32) -> eyre::Result<Option<CropBox>> {
        if !self.client_area {
            let Some(width) = even_dimension(frame_width) else {
                return Ok(None);
            };
            let Some(height) = even_dimension(frame_height) else {
                return Ok(None);
            };
            return Ok(Some(CropBox {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            }));
        }
        let hwnd = HWND(self.hwnd as *mut c_void);
        // SAFETY: hwnd is the discovered top-level window handle; IsIconic does not retain it.
        if unsafe { IsIconic(hwnd) }.as_bool() {
            return Ok(None);
        }
        let mut client_rect = RECT::default();
        // SAFETY: client_rect is valid writable storage and hwnd remains borrowed only for this call.
        unsafe { GetClientRect(hwnd, &raw mut client_rect) }?;
        // SAFETY: rechecking minimizes the minimize/restore race called out by OBS.
        if unsafe { IsIconic(hwnd) }.as_bool() {
            return Ok(None);
        }
        let client_width = u32::try_from(client_rect.right - client_rect.left).unwrap_or(0);
        let client_height = u32::try_from(client_rect.bottom - client_rect.top).unwrap_or(0);
        if client_width == 0 || client_height == 0 {
            return Ok(None);
        }
        let mut window_rect = RECT::default();
        // SAFETY: the output pointer references a RECT and its byte size is exact.
        unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut window_rect).cast::<c_void>(),
                u32::try_from(size_of::<RECT>())?,
            )
        }?;
        let mut client_origin = POINT::default();
        // SAFETY: client_origin is valid writable storage for the translated client (0, 0).
        if !unsafe { ClientToScreen(hwnd, &raw mut client_origin) }.as_bool() {
            return Ok(None);
        }
        Ok(compute_client_crop_box(
            frame_width,
            frame_height,
            window_rect.left,
            window_rect.top,
            client_origin.x,
            client_origin.y,
            client_width,
            client_height,
        ))
    }

    fn copy_cropped_frame(
        &self,
        source_texture: &ID3D11Texture2D,
        crop: CropBox,
    ) -> eyre::Result<()> {
        let width = crop.width();
        let height = crop.height();
        let mut staging_guard = self
            .staging_texture
            .lock()
            .unwrap_or_else(sync::PoisonError::into_inner);
        let recreate = match staging_guard.as_ref() {
            Some(texture) => {
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                // SAFETY: desc points to writable storage of the exact required type.
                unsafe { texture.GetDesc(&raw mut desc) };
                desc.Width != width || desc.Height != height
            }
            None => true,
        };
        if recreate {
            *staging_guard = Some(self.create_staging_texture(width, height)?);
        }
        let staging_texture = staging_guard
            .as_ref()
            .ok_or_else(|| eyre::eyre!("D3D11 staging texture was not created"))?;
        let source_box = D3D11_BOX {
            left: crop.left,
            top: crop.top,
            right: crop.right,
            bottom: crop.bottom,
            front: 0,
            back: 1,
        };
        // SAFETY: both textures remain alive, their formats match, and source_box
        // lies within the inspected source texture and staging texture dimensions.
        let () = unsafe {
            self.context.CopySubresourceRegion(
                staging_texture,
                0,
                0,
                0,
                0,
                source_texture,
                0,
                Some(&raw const source_box),
            );
        };
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: the staging texture has CPU-read usage and mapped points to valid output storage.
        unsafe {
            self.context
                .Map(staging_texture, 0, D3D11_MAP_READ, 0, Some(&raw mut mapped))
        }?;
        let copy_result = Self::copy_mapped_bgra(&mapped, width, height);
        // SAFETY: this balances the successful Map above; the CPU slice is no longer used.
        unsafe { self.context.Unmap(staging_texture, 0) };
        let bgra = copy_result?;
        let mut latest = self
            .latest_frame
            .lock()
            .unwrap_or_else(sync::PoisonError::into_inner);
        *latest = Some(LatestFrame {
            width,
            height,
            bgra,
        });
        Ok(())
    }

    fn create_staging_texture(&self, width: u32, height: u32) -> eyre::Result<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: u32::try_from(D3D11_CPU_ACCESS_READ.0)?,
            MiscFlags: 0,
        };
        let mut texture = None;
        // SAFETY: desc describes a valid staging texture and texture is valid output storage.
        unsafe {
            self.device
                .CreateTexture2D(&raw const desc, None, Some(&raw mut texture))
        }
        .wrap_err("Failed to create D3D11 staging texture")?;
        texture.ok_or_else(|| eyre::eyre!("D3D11 returned no staging texture"))
    }

    fn copy_mapped_bgra(
        mapped: &D3D11_MAPPED_SUBRESOURCE,
        width: u32,
        height: u32,
    ) -> eyre::Result<Vec<u8>> {
        eyre::ensure!(
            !mapped.pData.is_null(),
            "D3D11 returned a null readback pointer"
        );
        let row_pitch = usize::try_from(mapped.RowPitch)?;
        let row_bytes = usize::try_from(width)?
            .checked_mul(4)
            .ok_or_else(|| eyre::eyre!("readback row size overflow"))?;
        let mapped_bytes = usize::try_from(height)?
            .checked_sub(1)
            .and_then(|rows| rows.checked_mul(row_pitch))
            .and_then(|prefix| prefix.checked_add(row_bytes))
            .ok_or_else(|| eyre::eyre!("readback mapping size overflow"))?;
        // SAFETY: Map exposed at least the last tightly packed row at RowPitch stride;
        // the slice ends at the final required pixel rather than the padded allocation end.
        let source = unsafe { slice::from_raw_parts(mapped.pData.cast::<u8>(), mapped_bytes) };
        let mut bgra = Vec::new();
        copy_strided_bgra(source, row_pitch, width, height, &mut bgra);
        eyre::ensure!(
            bgra.len() == row_bytes * usize::try_from(height)?,
            "D3D11 readback geometry is inconsistent"
        );
        Ok(bgra)
    }

    fn recreate_if_needed(
        &self,
        sender: &Direct3D11CaptureFramePool,
        content_size: SizeInt32,
    ) -> eyre::Result<()> {
        if content_size.Width <= 0 || content_size.Height <= 0 {
            return Ok(());
        }
        let changed = {
            let last = self
                .last_content_size
                .lock()
                .unwrap_or_else(sync::PoisonError::into_inner);
            last.Width != content_size.Width || last.Height != content_size.Height
        };
        if changed {
            sender.Recreate(
                &self.direct3d_device,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                2,
                content_size,
            )?;
            let mut last = self
                .last_content_size
                .lock()
                .unwrap_or_else(sync::PoisonError::into_inner);
            *last = content_size;
        }
        Ok(())
    }
}
