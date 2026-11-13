//! Application icon for the windows (title bar, task bar, Alt+Tab), decoded
//! from `resources/cheatbox.ico`, which `build.rs` also embeds as the icon of
//! the Windows executable.
//!
//! Only uncompressed 24- and 32-bit BMP entries are decoded: the windows need
//! no PNG decoder, and the icon stays in one file.

use winit::window::Icon;

/// The icon file, embedded at compile time.
const ICON_FILE: &[u8] = include_bytes!("../../resources/cheatbox.ico");

/// Pixels of an icon entry, RGBA, top-down.
struct IconImage {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

/// The application icon; `None` if the icon file has no supported entry.
/// The window system scales it to the sizes it needs.
pub fn app_icon() -> Option<Icon> {
    let image = decode_ico(ICON_FILE)?;
    Icon::from_rgba(image.rgba, image.width, image.height).ok()
}

/// Decodes the largest uncompressed 24- or 32-bit BMP entry of an `.ico` file.
fn decode_ico(data: &[u8]) -> Option<IconImage> {
    // ICONDIR: reserved (0), type (1 = icon), entry count.
    if u16_at(data, 0)? != 0 || u16_at(data, 2)? != 1 {
        return None;
    }
    let count = usize::from(u16_at(data, 4)?);
    (0..count)
        .filter_map(|index| {
            // ICONDIRENTRY: 16 bytes, image size at 8, image offset at 12.
            let entry = 6 + 16 * index;
            let size = u32_at(data, entry + 8)? as usize;
            let offset = u32_at(data, entry + 12)? as usize;
            decode_dib(data.get(offset..offset.checked_add(size)?)?)
        })
        .max_by_key(|image| image.width)
}

/// Decodes a 24- or 32-bit `BI_RGB` device-independent bitmap as stored in
/// an icon: the height counts colour rows and AND mask rows, both bottom-up and
/// padded to 4 bytes. Colours are BGR(A); a 32-bit bitmap has its own alpha,
/// a 24-bit one is transparent where the AND mask bit is set.
fn decode_dib(dib: &[u8]) -> Option<IconImage> {
    let header_size = u32_at(dib, 0)? as usize;
    let width = u32_at(dib, 4)? as usize;
    let height = u32_at(dib, 8)? as usize / 2;
    let bit_count = usize::from(u16_at(dib, 14)?);
    let compression = u32_at(dib, 16)?;
    if header_size < 40
        || width == 0
        || height == 0
        || !matches!(bit_count, 24 | 32)
        || compression != 0
    {
        return None;
    }

    let bytes_per_pixel = bit_count / 8;
    let colour_stride = (width * bytes_per_pixel).next_multiple_of(4);
    let mask_stride = width.div_ceil(8).next_multiple_of(4);
    let colours = dib.get(header_size..header_size + colour_stride * height)?;
    let mask_start = header_size + colour_stride * height;
    let mask = dib.get(mask_start..mask_start + mask_stride * height)?;

    let mut rgba = Vec::with_capacity(width * height * 4);
    for row in (0..height).rev() {
        for column in 0..width {
            let pixel = &colours[row * colour_stride + column * bytes_per_pixel..];
            let alpha = if bytes_per_pixel == 4 {
                pixel[3]
            } else if mask[row * mask_stride + column / 8] & (0x80 >> (column % 8)) != 0 {
                0
            } else {
                255
            };
            rgba.extend([pixel[2], pixel[1], pixel[0], alpha]);
        }
    }
    Some(IconImage {
        rgba,
        width: u32::try_from(width).ok()?,
        height: u32::try_from(height).ok()?,
    })
}

fn u16_at(data: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        data.get(offset..offset + 2)?.try_into().ok()?,
    ))
}

fn u32_at(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An `.ico` file with one 2×2 entry of the given bit depth; `rows` are
    /// the colour rows followed by the AND mask rows, bottom-up and padded.
    fn tiny_ico(bit_count: u16, rows: &[&[u8]]) -> Vec<u8> {
        let mut dib = Vec::new();
        for value in [40u32, 2, 4] {
            dib.extend(value.to_le_bytes());
        }
        dib.extend(1u16.to_le_bytes());
        dib.extend(bit_count.to_le_bytes());
        dib.extend([0u8; 24]);
        for row in rows {
            dib.extend(*row);
        }

        let mut ico = vec![0, 0, 1, 0, 1, 0];
        ico.extend([2, 2, 0, 0]);
        ico.extend(1u16.to_le_bytes());
        ico.extend(bit_count.to_le_bytes());
        ico.extend(u32::try_from(dib.len()).unwrap().to_le_bytes());
        ico.extend(22u32.to_le_bytes());
        ico.extend(dib);
        ico
    }

    /// Top row red, green (half transparent); bottom row blue, transparent.
    fn tiny_ico_32_bit() -> Vec<u8> {
        tiny_ico(
            32,
            &[
                &[255, 0, 0, 255, 0, 0, 0, 0],
                &[0, 0, 255, 255, 0, 255, 0, 128],
                &[0; 4],
                &[0; 4],
            ],
        )
    }

    #[test]
    fn uses_the_alpha_channel_of_32_bit_entries() {
        let image = decode_ico(&tiny_ico_32_bit()).expect("icon decoded");
        assert_eq!((image.width, image.height), (2, 2));
        assert_eq!(
            image.rgba,
            [255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 255, 0, 0, 0, 0]
        );
    }

    #[test]
    fn uses_the_and_mask_of_24_bit_entries() {
        // Colour rows of 6 bytes padded to 8; mask bit 0x40 = second pixel.
        let ico = tiny_ico(
            24,
            &[
                &[255, 0, 0, 9, 9, 9, 0, 0],
                &[0, 0, 255, 0, 255, 0, 0, 0],
                &[0x40, 0, 0, 0],
                &[0, 0, 0, 0],
            ],
        );
        let image = decode_ico(&ico).expect("icon decoded");
        assert_eq!((image.width, image.height), (2, 2));
        assert_eq!(
            image.rgba,
            [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 9, 9, 9, 0]
        );
    }

    #[test]
    fn rejects_truncated_or_unsupported_data() {
        let ico = tiny_ico_32_bit();
        assert!(decode_ico(&ico[..ico.len() - 2]).is_none());
        assert!(decode_ico(&[0, 0, 2, 0, 0, 0]).is_none());

        let mut compressed = ico.clone();
        compressed[22 + 16] = 3; // BI_BITFIELDS
        assert!(decode_ico(&compressed).is_none());
    }

    #[test]
    fn largest_bitmap_entry_of_the_embedded_file() {
        // The 256 px entry is a PNG and is skipped.
        let image = decode_ico(ICON_FILE).expect("cheatbox.ico has a bitmap entry");
        assert_eq!((image.width, image.height), (64, 64));
        let alphas = image.rgba.iter().skip(3).step_by(4);
        assert!(alphas.clone().any(|&alpha| alpha == 255), "opaque pixels");
        assert!(
            alphas.clone().any(|&alpha| alpha == 0),
            "transparent pixels"
        );
        assert!(app_icon().is_some());
    }
}
