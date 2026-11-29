//! Conversion between Windows device-independent bitmaps (CF_DIB / CF_DIBV5 clipboard data) and
//! PNG, which is what FlowKVM sends between PCs. Pure byte handling: portable and unit-tested.

/// Largest image accepted from the clipboard, in pixels (about 16K × 6K).
pub const MAX_PIXELS: u64 = 100_000_000;

const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}
fn i32_at(b: &[u8], o: usize) -> Option<i32> {
    Some(i32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

/// Decode a packed DIB (BITMAPINFOHEADER/V4/V5 followed by pixels) into RGBA8.
/// Supports 24- and 32-bit uncompressed images, the formats Windows puts on the clipboard for
/// screenshots and copied pictures. Returns `(width, height, rgba)`.
pub fn dib_to_rgba(dib: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let header = u32_at(dib, 0)? as usize;
    if header < 40 || header > dib.len() {
        return None;
    }
    let width = i32_at(dib, 4)?;
    let raw_height = i32_at(dib, 8)?;
    let bits = u16_at(dib, 14)?;
    let compression = u32_at(dib, 16)?;
    let colors_used = u32_at(dib, 32)? as usize;
    if width <= 0 || raw_height == 0 || (bits != 24 && bits != 32) {
        return None;
    }
    let (w, h) = (width as u32, raw_height.unsigned_abs());
    if w as u64 * h as u64 > MAX_PIXELS {
        return None;
    }
    let mut offset = header;
    match compression {
        BI_RGB => {}
        BI_BITFIELDS if bits == 32 => {
            // Masks sit at offset 40 either way: right after a plain BITMAPINFOHEADER (and then
            // before the pixels), or inside V4/V5 headers.
            let (r, g, b) = (u32_at(dib, 40)?, u32_at(dib, 44)?, u32_at(dib, 48)?);
            if (r, g, b) != (0x00FF_0000, 0x0000_FF00, 0x0000_00FF) {
                return None; // unusual layouts (e.g. 5-6-5) are not worth supporting
            }
            if header == 40 {
                offset += 12;
            }
        }
        _ => return None,
    }
    offset += colors_used.min(256) * 4;
    let bpp = bits as usize / 8;
    let stride = (w as usize * bits as usize).div_ceil(32) * 4;
    let pixels = dib.get(offset..offset.checked_add(stride.checked_mul(h as usize)?)?)?;
    let top_down = raw_height < 0;
    let mut rgba = vec![0u8; w as usize * h as usize * 4];
    let mut any_alpha = false;
    for y in 0..h as usize {
        let src_y = if top_down { y } else { h as usize - 1 - y };
        let row = &pixels[src_y * stride..src_y * stride + w as usize * bpp];
        let out = &mut rgba[y * w as usize * 4..(y + 1) * w as usize * 4];
        for (px, o) in row.chunks_exact(bpp).zip(out.as_chunks_mut::<4>().0) {
            o[0] = px[2];
            o[1] = px[1];
            o[2] = px[0];
            o[3] = if bpp == 4 { px[3] } else { 255 };
            any_alpha |= bpp == 4 && px[3] != 0;
        }
    }
    // Most 32-bit clipboard bitmaps leave alpha at 0, meaning "no alpha": make them opaque.
    if bpp == 4 && !any_alpha {
        for a in rgba.iter_mut().skip(3).step_by(4) {
            *a = 255;
        }
    }
    Some((w, h, rgba))
}

pub fn rgba_to_png(w: u32, h: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(rgba.len() / 4);
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut writer = enc.write_header().ok()?;
        writer.write_image_data(rgba).ok()?;
    }
    Some(out)
}

/// Decode a PNG into RGBA8, refusing images over [`MAX_PIXELS`].
pub fn png_to_rgba(data: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(data));
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec.read_info().ok()?;
    let (w, h) = {
        let info = reader.info();
        (info.width, info.height)
    };
    if w == 0 || h == 0 || w as u64 * h as u64 > MAX_PIXELS {
        return None;
    }
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut buf).ok()?;
    let src = &buf[..frame.buffer_size()];
    let n = w as usize * h as usize;
    let mut rgba = Vec::with_capacity(n * 4);
    match frame.color_type {
        png::ColorType::Rgba => rgba.extend_from_slice(src),
        png::ColorType::Rgb => {
            for p in src.as_chunks::<3>().0 {
                rgba.extend_from_slice(&[p[0], p[1], p[2], 255]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for p in src.as_chunks::<2>().0 {
                rgba.extend_from_slice(&[p[0], p[0], p[0], p[1]]);
            }
        }
        png::ColorType::Grayscale => {
            for &g in src {
                rgba.extend_from_slice(&[g, g, g, 255]);
            }
        }
        png::ColorType::Indexed => return None, // expanded by normalize_to_color8
    }
    (rgba.len() == n * 4).then_some((w, h, rgba))
}

/// Encode RGBA8 as a packed bottom-up 32-bit DIB (BITMAPINFOHEADER + BGRA pixels) for CF_DIB.
pub fn rgba_to_dib(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(40 + rgba.len());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes()); // positive = bottom-up (most compatible)
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&BI_RGB.to_le_bytes());
    out.extend_from_slice(&(w * h * 4).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes()); // 72 DPI
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    let row = w as usize * 4;
    for y in (0..h as usize).rev() {
        for p in rgba[y * row..(y + 1) * row].as_chunks::<4>().0 {
            out.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(w: u32, h: u32) -> Vec<u8> {
        (0..w * h)
            .flat_map(|i| {
                [
                    (i * 7) as u8,
                    (i * 13) as u8,
                    (i * 29) as u8,
                    255 - (i as u8 % 3),
                ]
            })
            .collect()
    }

    #[test]
    fn dib_roundtrip_keeps_pixels_and_orientation() {
        let (w, h) = (5, 3);
        let rgba = sample(w, h);
        let dib = rgba_to_dib(w, h, &rgba);
        let (w2, h2, back) = dib_to_rgba(&dib).unwrap();
        assert_eq!((w2, h2), (w, h));
        assert_eq!(back, rgba);
    }

    #[test]
    fn png_roundtrip() {
        let (w, h) = (9, 4);
        let rgba = sample(w, h);
        let png = rgba_to_png(w, h, &rgba).unwrap();
        assert_eq!(&png[1..4], b"PNG");
        assert_eq!(png_to_rgba(&png).unwrap(), (w, h, rgba));
    }

    #[test]
    fn opaque_24bit_top_down_dib() {
        // 2×2, 24 bpp, top-down (negative height), rows padded to 8 bytes.
        let mut dib = Vec::new();
        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&2i32.to_le_bytes());
        dib.extend_from_slice(&(-2i32).to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&24u16.to_le_bytes());
        dib.extend_from_slice(&[0u8; 24]);
        dib.extend_from_slice(&[1, 2, 3, 4, 5, 6, 0, 0, 7, 8, 9, 10, 11, 12, 0, 0]);
        let (w, h, rgba) = dib_to_rgba(&dib).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(&rgba[..8], &[3, 2, 1, 255, 6, 5, 4, 255]);
        assert_eq!(&rgba[8..], &[9, 8, 7, 255, 12, 11, 10, 255]);
    }

    #[test]
    fn zero_alpha_32bit_becomes_opaque_and_garbage_is_rejected() {
        let rgba: Vec<u8> = [10u8, 20, 30, 0].repeat(4);
        let dib = rgba_to_dib(2, 2, &rgba);
        let (_, _, back) = dib_to_rgba(&dib).unwrap();
        assert!(back.iter().skip(3).step_by(4).all(|&a| a == 255));
        assert!(dib_to_rgba(&dib[..50]).is_none());
        assert!(dib_to_rgba(&[0u8; 10]).is_none());
        assert!(png_to_rgba(b"not a png").is_none());
    }
}
