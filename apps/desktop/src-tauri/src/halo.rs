//! A brief ring around the pointer when it arrives on this PC from another one, so it is easy
//! to spot after a switch.
//!
//! One small transparent, click-through, always-on-top window is created once and parked off
//! screen. Each arrival moves it under the pointer and restarts its animation; it is never
//! shown or focused again, so it can't take the keyboard away from what you are typing in.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "halo";
/// Window size in logical pixels (the ring is drawn inside it).
const SIZE: f64 = 160.0;
/// Where the window waits between arrivals.
const PARK: (i32, i32) = (-10000, -10000);

static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Create the halo window (once).
pub fn create(app: &AppHandle) {
    if app.get_webview_window(LABEL).is_some() {
        return;
    }
    let built = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("halo.html".into()))
        .title("FlowKVM pointer")
        .inner_size(SIZE, SIZE)
        .position(PARK.0 as f64, PARK.1 as f64)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible_on_all_workspaces(true)
        .visible(true)
        .build();
    match built {
        Ok(w) => {
            let _ = w.set_ignore_cursor_events(true);
            #[cfg(windows)]
            if let Ok(h) = w.hwnd() {
                make_tool_window(h.0 as isize, true);
            }
            // Some systems ignore an off-screen position at creation.
            let _ = w.set_position(PhysicalPosition::new(PARK.0, PARK.1));
        }
        Err(e) => tracing::warn!(error = %e, "pointer highlight unavailable"),
    }
}

/// Flash the ring around (x, y): physical pixels on Windows and Linux, points on macOS (the
/// units FlowKVM's input engine uses on each).
pub fn flash(app: &AppHandle, x: i32, y: i32) {
    create(app);
    let Some(w) = app.get_webview_window(LABEL) else {
        return;
    };
    #[cfg(target_os = "macos")]
    let _ = w.set_position(tauri::LogicalPosition::new(
        x as f64 - SIZE / 2.0,
        y as f64 - SIZE / 2.0,
    ));
    #[cfg(not(target_os = "macos"))]
    {
        let scale = app
            .monitor_from_point(x as f64, y as f64)
            .ok()
            .flatten()
            .map(|m| m.scale_factor())
            .unwrap_or(1.0);
        let half = (SIZE * scale / 2.0).round() as i32;
        let _ = w.set_position(PhysicalPosition::new(x - half, y - half));
    }
    let _ = w.eval("window.ping && window.ping()");
    let gen = GENERATION.fetch_add(1, Relaxed) + 1;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(900));
        if GENERATION.load(Relaxed) == gen {
            let _ = w.set_position(PhysicalPosition::new(PARK.0, PARK.1));
        }
    });
}

/// Keep a helper window out of Alt+Tab and from ever taking focus; `click_through` also lets
/// clicks pass to what is below.
#[cfg(windows)]
pub fn make_tool_window(hwnd: isize, click_through: bool) {
    win::make_overlay(hwnd, click_through);
}

#[cfg(windows)]
mod win {
    //! Win32 styles that keep helper windows out of Alt+Tab and from ever taking focus.
    #[link(name = "user32")]
    extern "system" {
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
    }
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TRANSPARENT: isize = 0x20;
    const WS_EX_TOOLWINDOW: isize = 0x80;
    const WS_EX_NOACTIVATE: isize = 0x0800_0000;
    const SW_HIDE: i32 = 0;
    const SW_SHOWNOACTIVATE: i32 = 4;

    pub fn make_overlay(hwnd: isize, click_through: bool) {
        let through = if click_through { WS_EX_TRANSPARENT } else { 0 };
        // SAFETY: plain calls on a window this process owns.
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(
                hwnd,
                GWL_EXSTYLE,
                ex | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | through,
            );
            // The window switcher reads the style when a window is shown.
            ShowWindow(hwnd, SW_HIDE);
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }
}
