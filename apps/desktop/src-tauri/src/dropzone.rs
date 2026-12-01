//! Drag files across the screen edge: while something is dragged against an edge that leads
//! to another PC, a small drop zone is placed (invisible) at that edge, and shows itself only
//! when files are dragged over it (holding the button for anything else shows nothing). Dropping files on it sends them to
//! that PC (they are saved in its Downloads, or the folder chosen there).

use crate::AppState;
use flowkvm_core::EngineEvent;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{
    AppHandle, DragDropEvent, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder,
    WindowEvent,
};

const LABEL: &str = "dropzone";
/// Size in logical pixels.
const W: f64 = 240.0;
const H: f64 = 96.0;
const PARK: (i32, i32) = (-10000, -10000);
/// How long the invisible zone waits for files to be dragged over it.
const WAIT_FOR_FILES: Duration = Duration::from_millis(1500);
/// How long the zone stays after files left it without being dropped.
const STAY_AFTER_LEAVE: Duration = Duration::from_secs(2);

static GENERATION: AtomicU64 = AtomicU64::new(0);
/// The PC dropped files go to (hex id).
static TARGET: Mutex<Option<String>> = Mutex::new(None);

fn create(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    if let Some(w) = app.get_webview_window(LABEL) {
        return Some(w);
    }
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("dropzone.html".into()))
        .title("FlowKVM drop zone")
        .inner_size(W, H)
        .position(PARK.0 as f64, PARK.1 as f64)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(true)
        .build()
        .map_err(|e| tracing::warn!(error = %e, "drop zone unavailable"))
        .ok()?;
    #[cfg(windows)]
    if let Ok(h) = w.hwnd() {
        crate::halo::make_tool_window(h.0 as isize, false);
    }
    let _ = w.set_position(PhysicalPosition::new(PARK.0, PARK.1));
    let handle = app.clone();
    let win = w.clone();
    w.on_window_event(move |ev| {
        let WindowEvent::DragDrop(d) = ev else { return };
        match d {
            DragDropEvent::Enter { paths, .. } => {
                if paths.is_empty() {
                    return; // text or something else that isn't files
                }
                GENERATION.fetch_add(1, Relaxed); // stays while files are over it
                let _ = win.eval("window.setOver && window.setOver(true)");
            }
            DragDropEvent::Over { .. } => {}
            DragDropEvent::Leave => {
                let _ = win.eval("window.setOver && window.setOver(false)");
                park_after(&win, STAY_AFTER_LEAVE);
            }
            DragDropEvent::Drop { paths, .. } => {
                park(&win);
                let target = TARGET.lock().ok().and_then(|t| t.clone());
                if let (Some(id), Some(s)) = (target, handle.try_state::<AppState>()) {
                    let engine = s.engine.clone();
                    let paths = paths.clone();
                    let app = handle.clone();
                    std::thread::spawn(move || {
                        if let Err(message) = engine.send_files(paths, Some(&id)) {
                            let _ = app.emit("engine-event", EngineEvent::Error { message });
                        }
                    });
                }
            }
            _ => {}
        }
    });
    Some(w)
}

fn park(w: &tauri::WebviewWindow) {
    GENERATION.fetch_add(1, Relaxed);
    let _ = w.eval("window.arm && window.arm()");
    let _ = w.set_position(PhysicalPosition::new(PARK.0, PARK.1));
}

/// Move the zone away after `after`, unless something happens to it first.
fn park_after(w: &tauri::WebviewWindow, after: Duration) {
    let gen = GENERATION.fetch_add(1, Relaxed) + 1;
    let w = w.clone();
    std::thread::spawn(move || {
        std::thread::sleep(after);
        if GENERATION.load(Relaxed) == gen {
            let _ = w.eval("window.arm && window.arm()");
            let _ = w.set_position(PhysicalPosition::new(PARK.0, PARK.1));
        }
    });
}

/// Show the drop zone at the edge where (x, y) is (physical pixels; points on macOS).
pub fn show(app: &AppHandle, machine_id: &str, name: &str, x: i32, y: i32) {
    let Some(w) = create(app) else { return };
    if let Ok(mut t) = TARGET.lock() {
        *t = Some(machine_id.to_string());
    }
    let mon = app.monitor_from_point(x as f64, y as f64).ok().flatten();
    let scale = mon.as_ref().map(|m| m.scale_factor()).unwrap_or(1.0);
    let (ww, wh) = ((W * scale) as i32, (H * scale) as i32);
    // Inside the screen, touching the edge the pointer is on, with the pointer over it.
    let (px, py) = match mon {
        Some(m) => {
            let (mx, my) = (m.position().x, m.position().y);
            let (mw, mh) = (m.size().width as i32, m.size().height as i32);
            let d = [x - mx, mx + mw - 1 - x, y - my, my + mh - 1 - y];
            let side = (0..4).min_by_key(|&i| d[i]).unwrap_or(1);
            let cx = (x - ww / 2).clamp(mx, mx + mw - ww);
            let cy = (y - wh / 2).clamp(my, my + mh - wh);
            match side {
                0 => (mx, cy),
                1 => (mx + mw - ww, cy),
                2 => (cx, my),
                _ => (cx, my + mh - wh),
            }
        }
        None => (x - ww, y - wh / 2),
    };
    #[cfg(target_os = "macos")]
    let _ = w.set_position(tauri::LogicalPosition::new(px as f64, py as f64));
    #[cfg(not(target_os = "macos"))]
    let _ = w.set_position(PhysicalPosition::new(px, py));
    // Invisible until files are dragged over it.
    let js = format!(
        "window.arm && window.arm(); window.setTarget && window.setTarget({})",
        serde_json::to_string(name).unwrap_or_else(|_| "\"\"".into())
    );
    let _ = w.eval(&js);
    park_after(&w, WAIT_FOR_FILES);
}
