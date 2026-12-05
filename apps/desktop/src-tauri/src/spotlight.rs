//! "Find my pointer": every screen of this PC dims, and a bright circle with a ring follows
//! the pointer for a moment, so it is easy to spot.
//!
//! One transparent, click-through, always-on-top window per screen, created when first needed
//! and parked off screen otherwise (like the dimming in dim.rs). While it shows, a thread
//! reads the pointer position about 60 times a second and moves the circle there.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

/// How long it shows after the last request (a laser pointer held on the phone keeps asking).
const SHOW_FOR: Duration = Duration::from_millis(900);
const PARK: (i32, i32) = (-10000, -10000);
const PREFIX: &str = "spot-";

static RUNNING: AtomicBool = AtomicBool::new(false);
static UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
static GENERATION: AtomicU64 = AtomicU64::new(0);

fn label(i: usize) -> String {
    format!("{PREFIX}{i}")
}

fn window(app: &AppHandle, i: usize) -> Option<tauri::WebviewWindow> {
    if let Some(w) = app.get_webview_window(&label(i)) {
        return Some(w);
    }
    let w = WebviewWindowBuilder::new(app, label(i), WebviewUrl::App("spotlight.html".into()))
        .title("FlowKVM spotlight")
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
        .map_err(|e| tracing::warn!(error = %e, "spotlight unavailable"))
        .ok()?;
    let _ = w.set_ignore_cursor_events(true);
    #[cfg(windows)]
    if let Ok(h) = w.hwnd() {
        crate::halo::make_tool_window(h.0 as isize, true);
    }
    let _ = w.set_position(PhysicalPosition::new(PARK.0, PARK.1));
    Some(w)
}

/// Create the windows ahead of time, so the first spotlight isn't missed while they load.
pub fn create(app: &AppHandle) {
    for i in 0..app.available_monitors().map(|m| m.len()).unwrap_or(1) {
        let _ = window(app, i);
    }
}

fn place(w: &tauri::WebviewWindow, m: &tauri::Monitor) {
    // Position first: arriving on a screen with other scaling resizes the window.
    let _ = w.set_position(*m.position());
    let _ = w.set_size(PhysicalSize::new(m.size().width, m.size().height));
}

/// Show the spotlight (or keep it on a little longer if it is already showing).
pub fn show(app: &AppHandle) {
    *UNTIL.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + SHOW_FOR);
    if RUNNING.swap(true, SeqCst) {
        return;
    }
    let gen = GENERATION.fetch_add(1, SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        let monitors = app.available_monitors().unwrap_or_default();
        let windows: Vec<_> = monitors
            .iter()
            .enumerate()
            .filter_map(|(i, m)| {
                let w = window(&app, i)?;
                place(&w, m);
                Some((w, m.clone()))
            })
            .collect();
        let started = Instant::now();
        loop {
            let until = UNTIL
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .unwrap_or(started);
            if Instant::now() >= until {
                break;
            }
            // Windows rescales a window that lands on a screen with other scaling a moment
            // later: cover each screen again early on.
            if started.elapsed() < Duration::from_millis(400) {
                for (w, m) in &windows {
                    place(w, m);
                }
            }
            if let Ok(p) = app.cursor_position() {
                for (w, m) in &windows {
                    let (mx, my) = (m.position().x as f64, m.position().y as f64);
                    let (mw, mh) = (m.size().width as f64, m.size().height as f64);
                    let here = p.x >= mx && p.x < mx + mw && p.y >= my && p.y < my + mh;
                    let js = if here {
                        let s = m.scale_factor();
                        format!(
                            "window.spot&&window.spot({},{},true)",
                            (p.x - mx) / s,
                            (p.y - my) / s
                        )
                    } else {
                        "window.spot&&window.spot(null,null,true)".to_string()
                    };
                    let _ = w.eval(&js);
                }
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        for (w, _) in &windows {
            let _ = w.eval("window.spot&&window.spot(null,null,false)");
        }
        RUNNING.store(false, SeqCst);
        std::thread::sleep(Duration::from_millis(260));
        // Park them unless it was asked for again meanwhile.
        if !RUNNING.load(SeqCst) && GENERATION.load(SeqCst) == gen {
            for (w, _) in &windows {
                let _ = w.set_position(PhysicalPosition::new(PARK.0, PARK.1));
            }
        }
    });
}
