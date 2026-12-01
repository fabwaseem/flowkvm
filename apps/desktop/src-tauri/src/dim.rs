//! Dims this PC's screens while the pointer is on another PC ("Dim the other screens"), so it
//! is always clear which PC you are using.
//!
//! One transparent, click-through, always-on-top window per screen fades a black veil in and
//! out. While the pointer is here the windows wait off screen, so they never cover anything.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::time::Duration;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

/// How dark the veil gets (0 clear, 1 black).
const LEVEL: f64 = 0.35;
const PARK: (i32, i32) = (-10000, -10000);
const PREFIX: &str = "dim-";

static DIMMED: AtomicBool = AtomicBool::new(false);
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn label(i: usize) -> String {
    format!("{PREFIX}{i}")
}

fn window(app: &AppHandle, i: usize) -> Option<tauri::WebviewWindow> {
    if let Some(w) = app.get_webview_window(&label(i)) {
        return Some(w);
    }
    let w = WebviewWindowBuilder::new(
        app,
        label(i),
        WebviewUrl::App(format!("dim.html#{LEVEL}").into()),
    )
    .title("FlowKVM dim")
    .inner_size(100.0, 100.0)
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
    .build()
    .map_err(|e| tracing::warn!(error = %e, "dimming unavailable"))
    .ok()?;
    let _ = w.set_ignore_cursor_events(true);
    #[cfg(windows)]
    if let Ok(h) = w.hwnd() {
        crate::halo::make_tool_window(h.0 as isize, true);
    }
    let _ = w.set_position(PhysicalPosition::new(PARK.0, PARK.1));
    Some(w)
}

/// Dim or clear this PC's screens. Cheap to call often: only a change does anything.
pub fn set(app: &AppHandle, dim: bool) {
    if DIMMED.swap(dim, SeqCst) == dim {
        return;
    }
    let gen = GENERATION.fetch_add(1, SeqCst) + 1;
    let monitors = app.available_monitors().unwrap_or_default();
    if dim {
        fn place(w: &tauri::WebviewWindow, m: &tauri::Monitor) {
            // Position first: arriving on a screen with other scaling resizes the window,
            // so the size is set after it is there.
            let _ = w.set_position(*m.position());
            let _ = w.set_size(PhysicalSize::new(m.size().width, m.size().height));
        }
        for (i, m) in monitors.iter().enumerate() {
            let Some(w) = window(app, i) else { continue };
            place(&w, m);
            let _ = w.eval(format!("window.setDim && window.setDim({LEVEL})"));
        }
        let count = monitors.len();
        // Windows applies the new scaling a moment later: cover each screen again then.
        let again = app.clone();
        std::thread::spawn(move || {
            for delay in [80, 400] {
                std::thread::sleep(Duration::from_millis(delay));
                if GENERATION.load(SeqCst) != gen {
                    return;
                }
                for (i, m) in monitors.iter().enumerate() {
                    if let Some(w) = again.get_webview_window(&label(i)) {
                        place(&w, m);
                    }
                }
            }
        });
        // Screens that went away since the last time: their windows wait off screen.
        let mut i = count;
        while let Some(w) = app.get_webview_window(&label(i)) {
            let _ = w.set_position(PhysicalPosition::new(PARK.0, PARK.1));
            i += 1;
        }
    } else {
        let mut i = 0;
        while let Some(w) = app.get_webview_window(&label(i)) {
            let _ = w.eval("window.setDim && window.setDim(0)");
            i += 1;
        }
        // Move them away once faded (unless dimmed again meanwhile).
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(260));
            if GENERATION.load(SeqCst) != gen {
                return;
            }
            let mut i = 0;
            while let Some(w) = app.get_webview_window(&label(i)) {
                let _ = w.set_position(PhysicalPosition::new(PARK.0, PARK.1));
                i += 1;
            }
        });
    }
}
