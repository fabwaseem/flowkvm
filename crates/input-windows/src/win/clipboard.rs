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
