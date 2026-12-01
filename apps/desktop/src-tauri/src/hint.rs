//! "Where the pointer will appear": near a screen edge that leads to another PC, a small label
//! with that PC's name shows at the edge, before the pointer crosses.
//!
//! One small transparent, click-through, always-on-top window, parked off screen when hidden
//! (like the pointer ring in halo.rs), so it never takes focus or covers anything.

use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "edge-hint";
/// Window size in logical pixels (the label is drawn inside it).
const W: f64 = 220.0;
const H: f64 = 40.0;
/// Gap between the edge and the label (logical pixels).
const GAP: f64 = 10.0;
const PARK: (i32, i32) = (-10000, -10000);

/// Create the label window ahead of time (its page must be loaded before the first label).
pub fn create(app: &AppHandle) {
    let _ = window(app);
}

fn window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    if let Some(w) = app.get_webview_window(LABEL) {
        return Some(w);
    }
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("hint.html".into()))
        .title("FlowKVM edge")
        .inner_size(W, H)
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
        .map_err(|e| tracing::warn!(error = %e, "edge label unavailable"))
        .ok()?;
    let _ = w.set_ignore_cursor_events(true);
    #[cfg(windows)]
    if let Ok(h) = w.hwnd() {
        crate::halo::make_tool_window(h.0 as isize, true);
    }
    let _ = w.set_position(PhysicalPosition::new(PARK.0, PARK.1));
    Some(w)
}

/// Show `name` next to the edge point (x, y) on `side` ("left", "right", "top", "bottom"),
/// or hide the label (`name` None). Physical pixels on Windows and Linux, points on macOS.
pub fn show(app: &AppHandle, name: Option<&str>, side: &str, x: i32, y: i32) {
    let Some(name) = name else {
        if let Some(w) = app.get_webview_window(LABEL) {
            let _ = w.eval("window.hint && window.hint(null)");
            let _ = w.set_position(PhysicalPosition::new(PARK.0, PARK.1));
        }
        return;
    };
    let Some(w) = window(app) else { return };
    // Top-left of the window, inside the screen next to the edge, in logical units.
    let place = |x: f64, y: f64| match side {
        "left" => (x + GAP, y - H / 2.0),
        "right" => (x - GAP - W, y - H / 2.0),
        "top" => (x - W / 2.0, y + GAP),
        _ => (x - W / 2.0, y - GAP - H),
    };
    #[cfg(target_os = "macos")]
    {
        let (lx, ly) = place(x as f64, y as f64);
        let _ = w.set_position(tauri::LogicalPosition::new(lx, ly));
    }
    #[cfg(not(target_os = "macos"))]
    {
        let scale = app
            .monitor_from_point(x as f64, y as f64)
            .ok()
            .flatten()
            .map(|m| m.scale_factor())
            .unwrap_or(1.0);
        let (lx, ly) = place(x as f64 / scale, y as f64 / scale);
        let _ = w.set_position(PhysicalPosition::new(
            (lx * scale).round() as i32,
            (ly * scale).round() as i32,
        ));
    }
    let js = format!(
        "window.hint && window.hint({}, {})",
        serde_json::to_string(name).unwrap_or_default(),
        serde_json::to_string(side).unwrap_or_default()
    );
    let _ = w.eval(&js);
}
