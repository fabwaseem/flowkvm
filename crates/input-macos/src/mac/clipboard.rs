//! Clipboard: text and pictures through `arboard` (NSPasteboard), files from file URLs.

use crate::{ClipLimits, ClipboardContent, MacError, MacResult};
use std::borrow::Cow;

fn board() -> MacResult<arboard::Clipboard> {
    arboard::Clipboard::new().map_err(|e| MacError::Failed(e.to_string()))
}

/// Clipboard text, if any (truncated readers return `None` for oversized text).
pub fn read_clipboard_text(max_bytes: usize) -> MacResult<Option<String>> {
    match board()?.get_text() {
        Ok(t) if t.len() <= max_bytes => Ok(Some(t)),
        Ok(_) => Ok(None),
        Err(arboard::Error::ContentNotAvailable) => Ok(None),
        Err(e) => Err(MacError::Failed(e.to_string())),
    }
}

/// Text, a picture or a file list, within `limits`.
pub fn read_clipboard(limits: ClipLimits) -> MacResult<Option<ClipboardContent>> {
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
                    let text = b
                        .get_text()
                        .ok()
                        .filter(|t| !t.is_empty() && t.len() <= limits.max_text_bytes);
                    return Ok(Some(ClipboardContent::Image { png, text }));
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

/// Put text, a picture or files on the clipboard.
pub fn write_clipboard(content: ClipboardContent) -> MacResult<()> {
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
            None => return Err(MacError::Failed("invalid PNG".into())),
        },
        ClipboardContent::Files(paths) => b.set().file_list(&paths),
    };
    r.map_err(|e| MacError::Failed(e.to_string()))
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
    let (w, h) = (info.width as usize, info.height as usize);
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
    Some((w, h, rgba))
}

/// NSPasteboard's change counter (changes on every copy, by any app).
pub fn clipboard_change_count() -> isize {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: documented NSPasteboard API.
        unsafe {
            let pb: *mut AnyObject = msg_send![class!(NSPasteboard), generalPasteboard];
            if pb.is_null() {
                return 0;
            }
            msg_send![pb, changeCount]
        }
    })
}
