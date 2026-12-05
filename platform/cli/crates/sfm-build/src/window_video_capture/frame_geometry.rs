use super::CropBox;

const BGRA_BYTES_PER_PIXEL: usize = 4;

/// Round a texture dimension down to a yuv420p-compatible value.
#[must_use]
pub fn even_dimension(value: u32) -> Option<u32> {
    let even = value & !1;
    (even >= 2).then_some(even)
}

/// Compute the client region relative to the DWM extended frame bounds.
///
/// This mirrors OBS's `get_client_box`: the client origin is clamped to the
/// texture origin, the extents are clamped to the texture, and the output is
/// rounded down to even dimensions for yuv420p.
#[must_use]
#[expect(
    clippy::too_many_arguments,
    reason = "The pure helper mirrors the native frame, window, and client geometry inputs without platform types."
)]
pub fn compute_client_crop_box(
    frame_width: u32,
    frame_height: u32,
    window_rect_left: i32,
    window_rect_top: i32,
    client_origin_x: i32,
    client_origin_y: i32,
    client_width: u32,
    client_height: u32,
) -> Option<CropBox> {
    let left_offset = i64::from(client_origin_x) - i64::from(window_rect_left);
    let top_offset = i64::from(client_origin_y) - i64::from(window_rect_top);
    let left = u32::try_from(left_offset.max(0))
        .unwrap_or(u32::MAX)
        .min(frame_width);
    let top = u32::try_from(top_offset.max(0))
        .unwrap_or(u32::MAX)
        .min(frame_height);
    let available_width = frame_width - left;
    let available_height = frame_height - top;
    let width = even_dimension(client_width.min(available_width))?;
    let height = even_dimension(client_height.min(available_height))?;
    Some(CropBox {
        left,
        top,
        right: left + width,
        bottom: top + height,
    })
}

/// Copy a possibly padded D3D11 readback into a tightly packed BGRA buffer.
///
/// Invalid dimensions, pitches, arithmetic, or short input produce an empty
/// output rather than indexing beyond the source mapping.
pub fn copy_strided_bgra(src: &[u8], row_pitch: usize, width: u32, height: u32, dst: &mut Vec<u8>) {
    dst.clear();
    let Ok(row_bytes) =
        usize::try_from(width).map(|width| width.saturating_mul(BGRA_BYTES_PER_PIXEL))
    else {
        return;
    };
    let Ok(height) = usize::try_from(height) else {
        return;
    };
    let Some(output_bytes) = row_bytes.checked_mul(height) else {
        return;
    };
    if row_pitch < row_bytes {
        return;
    }
    let Some(source_bytes) = height.checked_sub(1).and_then(|rows| {
        rows.checked_mul(row_pitch)
            .and_then(|prefix| prefix.checked_add(row_bytes))
    }) else {
        return;
    };
    if source_bytes > src.len() {
        return;
    }
    dst.reserve(output_bytes);
    for row in 0..height {
        let source_start = row * row_pitch;
        dst.extend_from_slice(&src[source_start..source_start + row_bytes]);
    }
}

/// Crop or zero-pad a tight BGRA frame into `FFmpeg`'s fixed-size rawvideo frame.
pub fn fit_frame_into_canvas(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    dst: &mut [u8],
) {
    dst.fill(0);
    let (Ok(src_w), Ok(src_h), Ok(dst_w), Ok(dst_h)) = (
        usize::try_from(src_w),
        usize::try_from(src_h),
        usize::try_from(dst_w),
        usize::try_from(dst_h),
    ) else {
        return;
    };
    let (Some(src_row_bytes), Some(dst_row_bytes)) = (
        src_w.checked_mul(BGRA_BYTES_PER_PIXEL),
        dst_w.checked_mul(BGRA_BYTES_PER_PIXEL),
    ) else {
        return;
    };
    if dst_row_bytes.checked_mul(dst_h) != Some(dst.len()) {
        return;
    }
    let copy_row_bytes = src_row_bytes.min(dst_row_bytes);
    let available_source_rows = src
        .len()
        .checked_div(src_row_bytes)
        .map_or(src_h, |rows| rows.min(src_h));
    for row in 0..available_source_rows.min(dst_h) {
        let src_start = row * src_row_bytes;
        let dst_start = row * dst_row_bytes;
        dst[dst_start..dst_start + copy_row_bytes]
            .copy_from_slice(&src[src_start..src_start + copy_row_bytes]);
    }
}
