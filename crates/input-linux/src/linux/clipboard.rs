//! Clipboard through `arboard` (X11 selections or Wayland data-control).

use crate::{ClipLimits, ClipboardContent, LinuxError, LinuxResult};
use std::borrow::Cow;

fn board() -> LinuxResult<arboard::Clipboard> {
    arboard::Clipboard::new().map_err(|e| LinuxError::Failed(e.to_string()))
}

pub fn read_clipboard_text(max_bytes: usize) -> LinuxResult<Option<String>> {
    match board()?.get_text() {
        Ok(t) if t.len() <= max_bytes => Ok(Some(t)),
        Ok(_) => Ok(None),
        Err(arboard::Error::ContentNotAvailable) => Ok(None),
        Err(e) => Err(LinuxError::Failed(e.to_string())),
    }
}

pub fn read_clipboard(limits: ClipLimits) -> LinuxResult<Option<ClipboardContent>> {
    let mut b = board()?;
    if limits.files {
        if let Ok(files) = b.get().file_list() {
            if !files.is_empty() {
                return Ok(Some(ClipboardContent::Files(files)));
            }
        }
    }
    if limits.images {
        if let Ok(img) = b.get_image() {
            if let Some(png) = encode_png(img.width, img.height, &img.bytes) {
                if png.len() <= limits.max_image_bytes {
                    return Ok(Some(ClipboardContent::Image { png, text: None }));
                }
            }
        }
    }
    let Some(text) = read_clipboard_text(limits.max_text_bytes)? else {
        return Ok(None);
    };
    // Formatting copied from a browser or an office app comes along as HTML.
    let html = b
        .get()
        .html()
        .ok()
        .filter(|h| !h.trim().is_empty() && h.len() <= limits.max_text_bytes * 3);
    Ok(Some(match html {
        Some(html) => ClipboardContent::Html { text, html },
        None => ClipboardContent::Text(text),
    }))
}

pub fn write_clipboard(content: ClipboardContent) -> LinuxResult<()> {
    let mut b = board()?;
    let r = match content {
        ClipboardContent::Text(t) => b.set_text(t),
        ClipboardContent::Html { text, html } => b.set_html(html, Some(text)),
        ClipboardContent::Image { png, .. } => match decode_png(&png) {
            Some((width, height, rgba)) => b.set_image(arboard::ImageData {
                width,
                height,
                bytes: Cow::Owned(rgba),
            }),
            None => return Err(LinuxError::Failed("invalid PNG".into())),
        },
        ClipboardContent::Files(paths) => b.set().file_list(&paths),
    };
    r.map_err(|e| LinuxError::Failed(e.to_string()))
}

fn encode_png(width: usize, height: usize, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, width as u32, height as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().ok()?;
    w.write_image_data(rgba).ok()?;
    w.finish().ok()?;
    Some(out)
}

fn decode_png(png: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(png));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut r = dec.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()?];
    let info = r.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::GrayscaleAlpha => buf
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[g, a]| [g, g, g, a])
            .collect(),
        _ => return None,
    };
    Some((info.width as usize, info.height as usize, rgba))
}

/// A cheap fingerprint of the clipboard (text and file list) to detect changes by polling.
pub(crate) fn clipboard_fingerprint() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    if let Ok(mut b) = arboard::Clipboard::new() {
        if let Ok(t) = b.get_text() {
            t.hash(&mut h);
        }
        if let Ok(f) = b.get().file_list() {
            f.hash(&mut h);
        }
    }
    h.finish()
}
