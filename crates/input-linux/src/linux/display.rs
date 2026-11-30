//! Monitors (RandR) and the cursor (X11 only: Wayland doesn't let clients move it).

use super::x11::X11;
use super::{session, Session};
use flowkvm_protocol::MonitorInfo;
use std::cell::RefCell;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::ConnectionExt as _;

/// Monitors in X screen pixels. Through XWayland this is the compositor's logical layout.
pub fn enumerate_monitors() -> Vec<MonitorInfo> {
    let Some(x) = X11::connect() else {
        return Vec::new();
    };
    let Ok(reply) = x
        .conn
        .randr_get_monitors(x.root, true)
        .map_err(|_| ())
        .and_then(|c| c.reply().map_err(|_| ()))
    else {
        return root_as_monitor(&x);
    };
    let mons: Vec<MonitorInfo> = reply
        .monitors
        .iter()
        .enumerate()
        .filter(|(_, m)| m.width > 0 && m.height > 0)
        .map(|(i, m)| MonitorInfo {
            id: format!("monitor-{i}"),
            x: m.x as i32,
            y: m.y as i32,
            width: m.width as u32,
            height: m.height as u32,
            dpi: dpi(m.width as u32, m.width_in_millimeters),
            primary: m.primary,
        })
        .collect();
    if mons.is_empty() {
        return root_as_monitor(&x);
    }
    // Exactly one primary keeps the layout's parking spot well-defined.
    if !mons.iter().any(|m| m.primary) {
        let mut mons = mons;
        mons[0].primary = true;
        return mons;
    }
    mons
}

fn root_as_monitor(x: &X11) -> Vec<MonitorInfo> {
    let Ok(geo) = x
        .conn
        .get_geometry(x.root)
        .map_err(|_| ())
        .and_then(|c| c.reply().map_err(|_| ()))
    else {
        return Vec::new();
    };
    vec![MonitorInfo {
        id: "screen".into(),
        x: 0,
        y: 0,
        width: geo.width.max(1) as u32,
        height: geo.height.max(1) as u32,
        dpi: 96,
        primary: true,
    }]
}

/// Rough DPI from the physical width, snapped to common scale steps (96, 120, 144, 192).
fn dpi(px: u32, mm: u32) -> u16 {
    if mm < 50 {
        return 96;
    }
    let raw = px as f64 / (mm as f64 / 25.4);
    if raw >= 170.0 {
        192
    } else if raw >= 130.0 {
        144
    } else if raw >= 110.0 {
        120
    } else {
        96
    }
}

thread_local! {
    static CURSOR_CONN: RefCell<Option<X11>> = const { RefCell::new(None) };
}

/// Move the pointer (X11 only; a no-op on Wayland, where clients can't warp it).
/// Under Wayland the pointer can't be moved directly: the position is handed to the portal
/// when the capture is released.
static PENDING_RELEASE: std::sync::Mutex<Option<(i32, i32)>> = std::sync::Mutex::new(None);

pub(crate) fn set_pending_release(p: Option<(i32, i32)>) {
    if let Ok(mut g) = PENDING_RELEASE.lock() {
        *g = p;
    }
}

pub(crate) fn take_pending_release() -> Option<(i32, i32)> {
    PENDING_RELEASE.lock().ok().and_then(|mut g| g.take())
}

pub fn set_cursor_pos(x: i32, y: i32) {
    if session() != Session::X11 {
        set_pending_release(Some((x, y)));
        return;
    }
    CURSOR_CONN.with(|c| {
        let mut c = c.borrow_mut();
        if c.is_none() {
            *c = X11::connect();
        }
        if let Some(conn) = c.as_ref() {
            let _ = conn.conn.warp_pointer(
                x11rb::NONE,
                conn.root,
                0,
                0,
                0,
                0,
                x.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
                y.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
            );
            conn.flush();
        }
    });
}

/// Bounding box of all monitors (for mapping absolute uinput positions).
pub(crate) fn desktop_bounds() -> (i32, i32, i32, i32) {
    let mons = enumerate_monitors();
    if mons.is_empty() {
        return (0, 0, 1920, 1080);
    }
    let x0 = mons.iter().map(|m| m.x).min().unwrap_or(0);
    let y0 = mons.iter().map(|m| m.y).min().unwrap_or(0);
    let x1 = mons
        .iter()
        .map(|m| m.x + m.width as i32)
        .max()
        .unwrap_or(1920);
    let y1 = mons
        .iter()
        .map(|m| m.y + m.height as i32)
        .max()
        .unwrap_or(1080);
    (x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
}
