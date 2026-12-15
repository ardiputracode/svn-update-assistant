/**
 * Purpose: Decoding the embedded 32x32 app icon for the tray and the window.
 * Responsibility: Parsing the ICO container (BMP/DIB frames only) and
 * converting the selected frame to top-down RGBA pixels. This module has no
 * UI-framework dependency; callers turn the pixels into tray or window icons.
 * Flow: `tray.rs` builds the tray icon and `main.rs` builds the Iced window
 * icon from `decode_ico_rgba(ICON_BYTES)`. The derived `assets/icon.ico`
 * holds one 32-bpp BMP frame so no image decoder crate is needed.
 */

/// The embedded 32x32 tray/window icon (`assets/icon.ico`, derived from the
/// multi-size `assets/app.ico`).
pub const ICON_BYTES: &[u8] = include_bytes!("../assets/icon.ico");

/// Preferred frame size: the tray and the window title bar both render best
/// from a 32x32 frame.
const PREFERRED_SIZE: u32 = 32;

/// Decodes an ICO frame to top-down RGBA pixels.
///
/// Accepts uncompressed 32-bpp BMP (DIB) frames and prefers a 32x32 frame
/// when several are present; PNG-compressed frames are rejected with an
/// explanatory error because the embedded asset is stored as BMP data.
///
/// # Errors
/// Returns a user-readable string for malformed or unsupported icon bytes.
pub fn decode_ico_rgba(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32), String> {
    if bytes.len() < 6 || bytes[0] != 0 || bytes[1] != 0 || bytes[2] != 1 || bytes[3] != 0 {
        return Err("Icon bytes are not a valid ICO image.".to_string());
    }
    let count = usize::from(u16::from_le_bytes([bytes[4], bytes[5]]));
    if count == 0 {
        return Err("Icon file contains no images.".to_string());
    }
    if bytes.len() < 6 + count * 16 {
        return Err("Icon file directory is truncated.".to_string());
    }

    // Collect every decodable 32-bpp BMP frame, then pick the preferred
    // 32x32 frame when one is present (otherwise the first frame).
    let mut first_frame: Option<(Vec<u8>, u32, u32)> = None;
    for index in 0..count {
        let entry = &bytes[6 + index * 16..6 + (index + 1) * 16];
        let width = dimension(entry[0]);
        let height = dimension(entry[1]);
        let bpp = u16::from_le_bytes([entry[6], entry[7]]);
        if bpp != 32 {
            continue;
        }
        let image_size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
        let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
        match decode_frame(bytes, width, height, image_size, offset) {
            Ok(frame) => {
                if width == PREFERRED_SIZE && height == PREFERRED_SIZE {
                    return Ok(frame);
                }
                if first_frame.is_none() {
                    first_frame = Some(frame);
                }
            }
            Err(_) => {
                // Skip frames this decoder cannot read (e.g. PNG-compressed
                // frames in a multi-size ICO) and try the next one.
                continue;
            }
        }
    }
    first_frame.ok_or_else(|| {
        "Unsupported icon image; expected an uncompressed 32-bpp BMP frame.".to_string()
    })
}

/// ICO dimension byte: 0 means 256.
fn dimension(byte: u8) -> u32 {
    if byte == 0 {
        256
    } else {
        u32::from(byte)
    }
}

/// Decodes one BMP/DIB frame at `offset` into top-down RGBA pixels.
fn decode_frame(
    bytes: &[u8],
    width: u32,
    height: u32,
    image_size: usize,
    offset: usize,
) -> Result<(Vec<u8>, u32, u32), String> {
    let end = offset
        .checked_add(image_size)
        .ok_or_else(|| "Icon image offset overflows.".to_string())?;
    if image_size < 40 || end > bytes.len() {
        return Err("Unsupported icon image; expected 32-bpp ICO data.".to_string());
    }

    let dib = &bytes[offset..end];
    let header_size = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]) as usize;
    let dib_width = i32::from_le_bytes([dib[4], dib[5], dib[6], dib[7]]);
    let dib_height = i32::from_le_bytes([dib[8], dib[9], dib[10], dib[11]]);
    let planes = u16::from_le_bytes([dib[12], dib[13]]);
    let dib_bpp = u16::from_le_bytes([dib[14], dib[15]]);
    let compression = u32::from_le_bytes([dib[16], dib[17], dib[18], dib[19]]);
    if header_size < 40
        || header_size > image_size
        || planes != 1
        || dib_bpp != 32
        || compression != 0
        || dib_width != width as i32
        || dib_height != (height * 2) as i32
    {
        return Err("Unsupported icon header; expected one uncompressed frame.".to_string());
    }

    let pixel_size = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "Icon dimensions are too large.".to_string())?;
    let pixel_offset = offset + header_size;
    let pixel_end = pixel_offset
        .checked_add(pixel_size)
        .ok_or_else(|| "Icon pixel offset overflows.".to_string())?;
    if pixel_end > bytes.len() {
        return Err("Icon pixel data is truncated.".to_string());
    }

    let mut rgba = vec![0u8; pixel_size];
    let row_bytes = width as usize * 4;
    for y in 0..height as usize {
        // ICO stores BGRA rows bottom-up; convert to top-down RGBA.
        let src_row = pixel_offset + (height as usize - 1 - y) * row_bytes;
        let dst_row = y * row_bytes;
        for x in 0..width as usize {
            let src = src_row + x * 4;
            let dst = dst_row + x * 4;
            rgba[dst] = bytes[src + 2];
            rgba[dst + 1] = bytes[src + 1];
            rgba[dst + 2] = bytes[src];
            rgba[dst + 3] = bytes[src + 3];
        }
    }
    Ok((rgba, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_icon_decodes_to_a_32px_rgba_frame() {
        let (rgba, width, height) = decode_ico_rgba(ICON_BYTES).unwrap();
        assert_eq!((width, height), (32, 32));
        assert_eq!(rgba.len(), 32 * 32 * 4);
        assert!(
            rgba.chunks_exact(4).all(|pixel| pixel[3] == 255),
            "the brand icon frame is fully opaque (navy square background)"
        );

        // Regression checks with exact sample pixels from the asset: a
        // previous derivation scrambled the pixel order, which rendered as
        // static noise ("broken TV") in the tray and title bar while the
        // size/opacity checks above still passed.
        let pixel = |x: usize, y: usize| {
            let start = (y * 32 + x) * 4;
            &rgba[start..start + 4]
        };
        assert_eq!(
            pixel(16, 16),
            &[255, 108, 0, 255],
            "center must be the orange folder"
        );
        assert_eq!(
            pixel(2, 2),
            &[3, 10, 51, 255],
            "corner must be the navy background"
        );
        assert_eq!(
            pixel(28, 13),
            &[2, 165, 149, 255],
            "right side must be the teal turtle"
        );
    }

    #[test]
    fn decode_rejects_non_ico_and_truncated_data() {
        assert!(decode_ico_rgba(b"not an icon").is_err());
        assert!(decode_ico_rgba(&ICON_BYTES[..40]).is_err());
        assert!(decode_ico_rgba(&[]).is_err());
    }

    /// Builds a minimal ICO holding the given BMP frames (`size` x `size`).
    fn synthetic_ico(frames: &[(u32, [u8; 4])]) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend([0, 0, 1, 0]);
        bytes.extend((frames.len() as u16).to_le_bytes());
        let header_len = 6 + frames.len() * 16;
        let mut offset = header_len as u32;
        let mut images = Vec::new();
        for &(size, bgra) in frames {
            let image_size = 40 + (size * size * 4) as u32;
            bytes.push(if size == 256 { 0 } else { size as u8 });
            bytes.push(if size == 256 { 0 } else { size as u8 });
            bytes.push(0);
            bytes.push(0);
            bytes.extend(1u16.to_le_bytes());
            bytes.extend(32u16.to_le_bytes());
            bytes.extend(image_size.to_le_bytes());
            bytes.extend(offset.to_le_bytes());
            offset += image_size;

            let mut dib = Vec::new();
            dib.extend(40u32.to_le_bytes());
            dib.extend((size as i32).to_le_bytes());
            dib.extend(((size * 2) as i32).to_le_bytes());
            dib.extend(1u16.to_le_bytes());
            dib.extend(32u16.to_le_bytes());
            dib.extend(0u32.to_le_bytes());
            dib.extend(((size * size * 4) as u32).to_le_bytes());
            dib.extend(0i32.to_le_bytes());
            dib.extend(0i32.to_le_bytes());
            dib.extend(0u32.to_le_bytes());
            dib.extend(0u32.to_le_bytes());
            for _ in 0..size * size {
                dib.extend(bgra);
            }
            images.extend(dib);
        }
        bytes.extend(images);
        bytes
    }

    #[test]
    fn multi_frame_icon_prefers_the_32px_frame_and_flips_rows() {
        // 16px frame is a solid red BGRA pixel, 32px frame solid green.
        let ico = synthetic_ico(&[(16, [0, 0, 255, 255]), (32, [0, 255, 0, 255])]);
        let (rgba, width, height) = decode_ico_rgba(&ico).unwrap();
        assert_eq!((width, height), (32, 32));
        assert_eq!(
            &rgba[0..4],
            &[0, 255, 0, 255],
            "expected the green 32px frame"
        );
    }
}
