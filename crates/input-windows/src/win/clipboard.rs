//! Text clipboard access (CF_UNICODETEXT).

use crate::{api_err, WinResult};
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::CF_UNICODETEXT;

/// Monotonic clipboard change counter maintained by Windows.
pub fn clipboard_sequence() -> u32 {
    // SAFETY: trivial getter.
    unsafe { GetClipboardSequenceNumber() }
}

fn open(hwnd: Option<HWND>) -> WinResult<()> {
    // Another application may briefly hold the clipboard; retry a few times.
    let mut last = None;
    for _ in 0..10 {
        // SAFETY: no pointers.
        match unsafe { OpenClipboard(hwnd.unwrap_or_default()) } {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Err(api_err("OpenClipboard", last.unwrap()))
}

/// Read clipboard text, limited to `max_bytes` of UTF-8 (longer text returns `None`).
pub fn read_clipboard_text(max_bytes: usize) -> WinResult<Option<String>> {
    // SAFETY: clipboard is opened/closed around all accesses; the global memory is locked
    // while read and its size bounds the read.
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_err() {
            return Ok(None);
        }
        open(None)?;
        let result = (|| {
            let h = match GetClipboardData(CF_UNICODETEXT.0 as u32) {
                Ok(h) => h,
                Err(_) => return Ok(None),
            };
            let hg = HGLOBAL(h.0);
            let size = GlobalSize(hg) / 2;
            if size == 0 || size > max_bytes * 2 {
                return Ok(None);
            }
            let p = GlobalLock(hg) as *const u16;
            if p.is_null() {
                return Ok(None);
            }
            let slice = std::slice::from_raw_parts(p, size);
            let len = slice.iter().position(|&c| c == 0).unwrap_or(size);
            let s = String::from_utf16_lossy(&slice[..len]);
            let _ = GlobalUnlock(hg);
            if s.len() > max_bytes {
                return Ok(None);
            }
            Ok(Some(s))
        })();
        let _ = CloseClipboard();
        result
    }
}

/// Replace the clipboard with `text`. `hwnd` must be a window owned by the calling thread.
pub fn write_clipboard_text(hwnd: HWND, text: &str) -> WinResult<()> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: allocate movable global memory, copy, hand ownership to the clipboard.
    unsafe {
        open(Some(hwnd))?;
        let r = (|| {
            EmptyClipboard().map_err(|e| api_err("EmptyClipboard", e))?;
            let hg = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)
                .map_err(|e| api_err("GlobalAlloc", e))?;
            let p = GlobalLock(hg) as *mut u16;
            if p.is_null() {
                return Err(crate::WinError::Api {
                    api: "GlobalLock",
                    message: "null".into(),
                });
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
            let _ = GlobalUnlock(hg);
            SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(hg.0))
                .map_err(|e| api_err("SetClipboardData", e))?;
            Ok(())
        })();
        let _ = CloseClipboard();
        r
    }
}

/* ───────────────────────────── Images and files ───────────────────────────── */

use crate::{ClipLimits, ClipboardContent};
use std::path::PathBuf;
use std::sync::OnceLock;
use windows::core::w;
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;

const CF_DIB: u32 = 8;
const CF_HDROP: u32 = 15;
const CF_DIBV5: u32 = 17;
/// Upper bound for one file list (paths) read from the clipboard.
const MAX_DROP_FILES: usize = 10_000;

/// "PNG": registered by browsers, Office and Snipping Tool; keeps transparency.
fn cf_png() -> u32 {
    static F: OnceLock<u32> = OnceLock::new();
    // SAFETY: constant wide string.
    *F.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("PNG")) })
}

/// "Preferred DropEffect": tells Explorer whether pasted files are copied or moved.
fn cf_drop_effect() -> u32 {
    static F: OnceLock<u32> = OnceLock::new();
    // SAFETY: constant wide string.
    *F.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) })
}

fn cf_html() -> u32 {
    static F: OnceLock<u32> = OnceLock::new();
    // SAFETY: constant string.
    *F.get_or_init(|| unsafe { RegisterClipboardFormatW(w!("HTML Format")) })
}

/// The fragment of a "HTML Format" clipboard entry (UTF-8 with a header of byte offsets).
pub fn parse_cf_html(b: &[u8]) -> Option<String> {
    let head = std::str::from_utf8(&b[..b.len().min(400)])
        .unwrap_or_else(|e| std::str::from_utf8(&b[..e.valid_up_to()]).unwrap_or_default());
    let field = |name: &str| -> Option<usize> {
        let i = head.find(name)? + name.len();
        head[i..].split(['\r', '\n']).next()?.trim().parse().ok()
    };
    let (s, e) = (field("StartFragment:")?, field("EndFragment:")?);
    let frag = b.get(s..e.min(b.len()))?;
    let html = String::from_utf8_lossy(frag)
        .trim_end_matches('\0')
        .to_string();
    (!html.trim().is_empty()).then_some(html)
}

/// A "HTML Format" clipboard entry for an HTML fragment.
pub fn build_cf_html(fragment: &str) -> Vec<u8> {
    const HEAD: &str = "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n";
    let pre = "<html><body>\r\n<!--StartFragment-->";
    let post = "<!--EndFragment-->\r\n</body></html>";
    let start_html = HEAD.len();
    let start_frag = start_html + pre.len();
    let end_frag = start_frag + fragment.len();
    let end_html = end_frag + post.len();
    let head = format!(
        "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_frag:010}\r\nEndFragment:{end_frag:010}\r\n"
    );
    let mut v = Vec::with_capacity(end_html + 1);
    v.extend_from_slice(head.as_bytes());
    v.extend_from_slice(pre.as_bytes());
    v.extend_from_slice(fragment.as_bytes());
    v.extend_from_slice(post.as_bytes());
    v.push(0);
    v
}

fn available(fmt: u32) -> bool {
    // SAFETY: no pointers.
    unsafe { IsClipboardFormatAvailable(fmt).is_ok() }
}

/// Copy the bytes of a clipboard format (the clipboard must be open). `None` if absent or
/// larger than `max`.
unsafe fn global_bytes(fmt: u32, max: usize) -> Option<Vec<u8>> {
    let h = GetClipboardData(fmt).ok()?;
    let hg = HGLOBAL(h.0);
    let size = GlobalSize(hg);
    if size == 0 || size > max {
        return None;
    }
    let p = GlobalLock(hg) as *const u8;
    if p.is_null() {
        return None;
    }
    let v = std::slice::from_raw_parts(p, size).to_vec();
    let _ = GlobalUnlock(hg);
    Some(v)
}

/// Parse a DROPFILES block (CF_HDROP) into paths.
fn parse_dropfiles(b: &[u8]) -> Option<Vec<PathBuf>> {
    let offset = u32::from_le_bytes(b.get(0..4)?.try_into().ok()?) as usize;
    let wide = i32::from_le_bytes(b.get(16..20)?.try_into().ok()?) != 0;
    let body = b.get(offset..)?;
    let mut out = Vec::new();
    if wide {
        let units: Vec<u16> = body
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        for s in units.split(|&u| u == 0) {
            if s.is_empty() {
                break;
            }
            out.push(PathBuf::from(String::from_utf16_lossy(s)));
            if out.len() > MAX_DROP_FILES {
                return None;
            }
        }
    } else {
        for s in body.split(|&c| c == 0) {
            if s.is_empty() {
                break;
            }
            out.push(PathBuf::from(String::from_utf8_lossy(s).into_owned()));
            if out.len() > MAX_DROP_FILES {
                return None;
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Build a DROPFILES block (wide paths, double-NUL terminated).
pub fn build_dropfiles(paths: &[PathBuf]) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&20u32.to_le_bytes()); // pFiles: strings start after the header
    v.extend_from_slice(&[0u8; 8]); // pt
    v.extend_from_slice(&0i32.to_le_bytes()); // fNC
    v.extend_from_slice(&1i32.to_le_bytes()); // fWide
    for p in paths {
        for u in p.as_os_str().to_string_lossy().encode_utf16() {
            v.extend_from_slice(&u.to_le_bytes());
        }
        v.extend_from_slice(&[0, 0]);
    }
    v.extend_from_slice(&[0, 0]);
    v
}

enum RawImage {
    Png(Vec<u8>),
    Dib(Vec<u8>),
}

fn utf16_bytes_to_string(b: &[u8]) -> String {
    let u: Vec<u16> = b
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&c| c != 0)
        .collect();
    String::from_utf16_lossy(&u)
}

/// Read what the clipboard holds: files, else a picture (with any text), else text. The
/// clipboard is held open only while bytes are copied; conversion happens afterwards.
pub fn read_clipboard(limits: ClipLimits) -> WinResult<Option<ClipboardContent>> {
    // Generous cap for raw bitmap bytes (a 100-megapixel 32-bit DIB is 400 MB); conversion
    // refuses oversized pictures later.
    const MAX_RAW_IMAGE: usize = 512 << 20;
    // SAFETY: the clipboard is opened and closed around all reads.
    let (files, text, image) = unsafe {
        open(None)?;
        let files = if limits.files && available(CF_HDROP) {
            global_bytes(CF_HDROP, 64 << 20).and_then(|b| parse_dropfiles(&b))
        } else {
            None
        };
        let mut text = None;
        let mut image = None;
        let mut html = None;
        if files.is_none() {
            if available(CF_UNICODETEXT.0 as u32) {
                text = global_bytes(CF_UNICODETEXT.0 as u32, limits.max_text_bytes * 2 + 2)
                    .map(|b| utf16_bytes_to_string(&b))
                    .filter(|s| !s.is_empty() && s.len() <= limits.max_text_bytes);
            }
            if text.is_some() && available(cf_html()) {
                html = global_bytes(cf_html(), limits.max_text_bytes * 4)
                    .and_then(|b| parse_cf_html(&b))
                    .filter(|h| h.len() <= limits.max_text_bytes * 3);
            }
            if limits.images {
                image = if available(cf_png()) {
                    global_bytes(cf_png(), limits.max_image_bytes).map(RawImage::Png)
                } else if available(CF_DIBV5) {
                    global_bytes(CF_DIBV5, MAX_RAW_IMAGE).map(RawImage::Dib)
                } else if available(CF_DIB) {
                    global_bytes(CF_DIB, MAX_RAW_IMAGE).map(RawImage::Dib)
                } else {
                    None
                };
            }
        }
        let _ = CloseClipboard();
        (files, (text, html), image)
    };
    let (text, html) = text;
    if let Some(f) = files {
        return Ok(Some(ClipboardContent::Files(f)));
    }
    let png = match image {
        Some(RawImage::Png(p)) if p.starts_with(b"\x89PNG") => Some(p),
        Some(RawImage::Dib(d)) => crate::dib::dib_to_rgba(&d)
            .and_then(|(w, h, rgba)| crate::dib::rgba_to_png(w, h, &rgba))
            .filter(|p| p.len() <= limits.max_image_bytes),
        _ => None,
    };
    Ok(match (png, text, html) {
        (Some(png), text, _) => Some(ClipboardContent::Image { png, text }),
        (None, Some(text), Some(html)) => Some(ClipboardContent::Html { text, html }),
        (None, Some(t), None) => Some(ClipboardContent::Text(t)),
        (None, None, _) => None,
    })
}

unsafe fn set_global(fmt: u32, bytes: &[u8]) -> WinResult<()> {
    let hg =
        GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).map_err(|e| api_err("GlobalAlloc", e))?;
    let p = GlobalLock(hg) as *mut u8;
    if p.is_null() {
        return Err(crate::WinError::Api {
            api: "GlobalLock",
            message: "null".into(),
        });
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
    let _ = GlobalUnlock(hg);
    SetClipboardData(fmt, HANDLE(hg.0)).map_err(|e| api_err("SetClipboardData", e))?;
    Ok(())
}

fn text_item(t: &str) -> (u32, Vec<u8>) {
    let mut v = Vec::with_capacity(t.len() * 2 + 2);
    for u in t.encode_utf16() {
        v.extend_from_slice(&u.to_le_bytes());
    }
    v.extend_from_slice(&[0, 0]);
    (CF_UNICODETEXT.0 as u32, v)
}

/// Replace the clipboard with `content`. `hwnd` must be a window owned by the calling thread.
/// Pictures are offered as PNG and as a bitmap (so every app can paste them); files as an
/// Explorer file list marked "copy".
pub fn write_clipboard(hwnd: HWND, content: &ClipboardContent) -> WinResult<()> {
    // Prepare everything before taking the clipboard.
    let mut items: Vec<(u32, Vec<u8>)> = Vec::new();
    match content {
        ClipboardContent::Text(t) => items.push(text_item(t)),
        ClipboardContent::Html { text, html } => {
            items.push(text_item(text));
            items.push((cf_html(), build_cf_html(html)));
        }
        ClipboardContent::Image { png, text } => {
            let (w, h, rgba) = crate::dib::png_to_rgba(png).ok_or(crate::WinError::Api {
                api: "png",
                message: "not a valid PNG".into(),
            })?;
            items.push((CF_DIB, crate::dib::rgba_to_dib(w, h, &rgba)));
            items.push((cf_png(), png.clone()));
            if let Some(t) = text {
                items.push(text_item(t));
            }
        }
        ClipboardContent::Files(paths) => {
            items.push((CF_HDROP, build_dropfiles(paths)));
            items.push((cf_drop_effect(), 1u32.to_le_bytes().to_vec())); // DROPEFFECT_COPY
        }
    }
    // SAFETY: open, empty, set and close; each global handle is handed to the clipboard.
    unsafe {
        open(Some(hwnd))?;
        let r = (|| {
            EmptyClipboard().map_err(|e| api_err("EmptyClipboard", e))?;
            for (fmt, bytes) in &items {
                set_global(*fmt, bytes)?;
            }
            Ok(())
        })();
        let _ = CloseClipboard();
        r
    }
}

#[cfg(test)]
mod rich_tests {
    use super::*;

    #[test]
    fn cf_html_roundtrip() {
        let frag = "<b>Bold</b> and <i>ünï</i>";
        let b = build_cf_html(frag);
        assert_eq!(parse_cf_html(&b).as_deref(), Some(frag));
    }

    #[test]
    fn dropfiles_roundtrip() {
        let paths = vec![
            PathBuf::from(r"C:\Temp\a b.txt"),
            PathBuf::from("D:\\\u{dc}n\u{ef}code\\folder"),
        ];
        assert_eq!(parse_dropfiles(&build_dropfiles(&paths)).unwrap(), paths);
        assert!(parse_dropfiles(&[0u8; 8]).is_none());
    }
}
