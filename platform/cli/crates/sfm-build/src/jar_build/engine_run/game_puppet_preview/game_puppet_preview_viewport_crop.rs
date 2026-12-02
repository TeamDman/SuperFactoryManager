use super::game_puppet_preview_variant_observation::GamePuppetPreviewVariantObservation;
use facet::Facet;

#[derive(Clone, Debug, Facet, PartialEq, Eq)]
pub struct GamePuppetPreviewViewportCrop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[must_use]
pub fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    if bytes.len() < 24 || bytes[..8] != PNG_SIGNATURE || bytes[12..16] != *b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    (width > 0 && height > 0).then_some((width, height))
}

const MAX_PUPPET_CAPTION_PIXEL_HEIGHT: u32 = 1_024;

pub(super) fn captioned_viewport_geometry(
    artifact_width: u32,
    artifact_height: u32,
    viewport: &GamePuppetPreviewVariantObservation,
) -> eyre::Result<(u32, GamePuppetPreviewViewportCrop)> {
    let framebuffer_width = u32::from(viewport.framebuffer_width);
    let framebuffer_height = u32::from(viewport.framebuffer_height);
    if artifact_width != framebuffer_width || artifact_height <= framebuffer_height {
        eyre::bail!(
            "Captioned preview artifact is {artifact_width}x{artifact_height}, but its native framebuffer is {framebuffer_width}x{framebuffer_height}"
        );
    }
    let caption_pixel_height = artifact_height - framebuffer_height;
    if caption_pixel_height > MAX_PUPPET_CAPTION_PIXEL_HEIGHT {
        eyre::bail!(
            "Captioned preview added {caption_pixel_height} pixels, exceeding the bounded {}-pixel caption area",
            MAX_PUPPET_CAPTION_PIXEL_HEIGHT
        );
    }
    Ok((
        caption_pixel_height,
        GamePuppetPreviewViewportCrop {
            x: 0,
            y: caption_pixel_height,
            width: framebuffer_width,
            height: framebuffer_height,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::super::game_puppet_preview_variant_observation::GamePuppetPreviewVariantObservation;
    use super::GamePuppetPreviewViewportCrop;
    use super::captioned_viewport_geometry;
    use super::png_dimensions;

    #[test]
    fn png_dimensions_require_a_complete_ihdr() {
        let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13];
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&1280_u32.to_be_bytes());
        png.extend_from_slice(&720_u32.to_be_bytes());
        assert_eq!(png_dimensions(&png), Some((1280, 720)));
        assert_eq!(png_dimensions(&png[..23]), None);
        assert_eq!(png_dimensions(&[0; 24]), None);
    }

    #[test]
    fn captioned_capture_records_a_bounded_native_viewport_crop() {
        let normal = GamePuppetPreviewVariantObservation {
            actual_window_width: 1280,
            actual_window_height: 720,
            framebuffer_width: 1280,
            framebuffer_height: 720,
            requested_gui_scale: "auto".to_string(),
            effective_gui_scale: 3,
            logical_width: 427,
            logical_height: 240,
        };
        let (caption, crop) =
            captioned_viewport_geometry(1280, 834, &normal).expect("normal caption geometry");
        assert_eq!(caption, 114);
        assert_eq!(
            crop,
            GamePuppetPreviewViewportCrop {
                x: 0,
                y: 114,
                width: 1280,
                height: 720,
            }
        );

        let scale_seven = GamePuppetPreviewVariantObservation {
            actual_window_width: 3840,
            actual_window_height: 2130,
            framebuffer_width: 3840,
            framebuffer_height: 2130,
            requested_gui_scale: "7".to_string(),
            effective_gui_scale: 7,
            logical_width: 549,
            logical_height: 305,
        };
        let (caption, crop) = captioned_viewport_geometry(3840, 2396, &scale_seven)
            .expect("GUI-scale-7 caption geometry");
        assert_eq!(caption, 266);
        assert_eq!(crop.y, 266);
        assert_eq!((crop.width, crop.height), (3840, 2130));

        let _ = captioned_viewport_geometry(1279, 834, &normal).unwrap_err();
        let _ = captioned_viewport_geometry(1280, 1745, &normal).unwrap_err();
    }
}
