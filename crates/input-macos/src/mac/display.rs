//! Displays and the cursor, in global display points.

use super::ffi::*;
use flowkvm_protocol::MonitorInfo;
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

/// Active displays with their bounds in points and `dpi = 96 × backing scale`.
pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    let mut ids = [0u32; 32];
    let mut n = 0u32;
    // SAFETY: the buffer holds 32 ids and we pass its length.
    if unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut n) } != 0 {
        return Vec::new();
    }
    // SAFETY: plain query.
    let main = unsafe { CGMainDisplayID() };
    ids[..n as usize]
        .iter()
        .map(|&id| {
            // SAFETY: id comes from the active display list.
            let b = unsafe { CGDisplayBounds(id) };
            MonitorInfo {
                id: format!("display-{id}"),
                x: b.origin.x.round() as i32,
                y: b.origin.y.round() as i32,
                width: b.size.width.round().max(1.0) as u32,
                height: b.size.height.round().max(1.0) as u32,
                dpi: (96.0 * backing_scale(id)).round() as u16,
                primary: id == main,
            }
        })
        .collect()
}

/// Physical pixels per point (2.0 on Retina).
fn backing_scale(id: CGDirectDisplayID) -> f64 {
    // SAFETY: CGDisplayCopyDisplayMode returns an owned mode or null.
    unsafe {
        let mode = CGDisplayCopyDisplayMode(id);
        if mode.is_null() {
            return 1.0;
        }
        let px = CGDisplayModeGetPixelWidth(mode) as f64;
        let pt = CGDisplayModeGetWidth(mode) as f64;
        CGDisplayModeRelease(mode);
        if pt > 0.0 {
            (px / pt).clamp(1.0, 4.0)
        } else {
            1.0
        }
    }
}

/// Bounds of every active display, for clamping injected positions.
pub(crate) fn display_rects() -> Vec<CGRect> {
    let mut ids = [0u32; 32];
    let mut n = 0u32;
    // SAFETY: as above.
    if unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut n) } != 0 {
        return Vec::new();
    }
    ids[..n as usize]
        .iter()
        // SAFETY: ids from the active list.
        .map(|&id| unsafe { CGDisplayBounds(id) })
        .collect()
}

/// The nearest point that lies on a display (macOS ignores events posted off-screen).
pub(crate) fn clamp_to_displays(p: CGPoint, rects: &[CGRect]) -> CGPoint {
    if rects.is_empty() || rects.iter().any(|r| r.contains(p)) {
        return p;
    }
    let mut best = p;
    let mut best_d = f64::MAX;
    for r in rects {
        let q = CGPoint {
            x: p.x.clamp(r.origin.x, r.origin.x + r.size.width - 1.0),
            y: p.y.clamp(r.origin.y, r.origin.y + r.size.height - 1.0),
        };
        let d = (q.x - p.x).powi(2) + (q.y - p.y).powi(2);
        if d < best_d {
            best_d = d;
            best = q;
        }
    }
    best
}

static PARK_X: AtomicI32 = AtomicI32::new(0);
static PARK_Y: AtomicI32 = AtomicI32::new(0);
/// The cursor is detached from the mouse (another PC has control).
static DETACHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Where the cursor is parked while another PC has control.
pub(crate) fn park() -> (i32, i32) {
    (PARK_X.load(Relaxed), PARK_Y.load(Relaxed))
}

/// Detach the cursor from the mouse while another PC has control: the cursor stays parked and
/// events still carry the mouse's movement (kCGMouseEventDeltaX/Y). No per-event warping, so
/// nothing races with events already in flight.
pub(crate) fn set_detached(on: bool) {
    if DETACHED.swap(on, Relaxed) != on {
        // SAFETY: plain call.
        unsafe {
            CGAssociateMouseAndMouseCursorPosition(!on);
        }
    }
}

pub(crate) fn is_detached() -> bool {
    DETACHED.load(Relaxed)
}

/// Move the cursor without generating a mouse event (used to park it while another PC has
/// control, and to place it when control returns).
pub fn set_cursor_pos(x: i32, y: i32) {
    PARK_X.store(x, Relaxed);
    PARK_Y.store(y, Relaxed);
    warp_back();
}

/// Put the cursor back where [`set_cursor_pos`] last placed it.
pub(crate) fn warp_back() {
    let p = CGPoint {
        x: PARK_X.load(Relaxed) as f64,
        y: PARK_Y.load(Relaxed) as f64,
    };
    // SAFETY: plain calls. Re-associating avoids the ~0.25 s freeze that follows a warp; while
    // detached it stays detached.
    unsafe {
        CGWarpMouseCursorPosition(p);
        if !DETACHED.load(Relaxed) {
            CGAssociateMouseAndMouseCursorPosition(true);
        }
    }
}

/// Where the cursor is now.
pub fn cursor_pos() -> (f64, f64) {
    // SAFETY: an event created without a source carries the current location.
    unsafe {
        let ev = CGEventCreate(std::ptr::null_mut());
        if ev.is_null() {
            return (0.0, 0.0);
        }
        let p = CGEventGetLocation(ev);
        CFRelease(ev);
        (p.x, p.y)
    }
}
