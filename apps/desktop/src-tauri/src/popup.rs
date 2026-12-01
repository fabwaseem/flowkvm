//! Transfer progress in a small panel at the bottom-right of the screen, outside the main
//! window, on both PCs (like Windows' own copy progress). It appears while pictures or files
//! move and a few seconds after, and never takes the keyboard focus.

use flowkvm_core::transfer::{TransferState, TransferView};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "transfers";
const WIDTH: f64 = 380.0;
/// One card plus the gap below it, and the panel's padding (logical pixels).
const CARD: f64 = 92.0;
const PAD: f64 = 16.0;
/// Finished transfers stay this long.
pub const LINGER_SECS: u64 = 6;
const MAX_CARDS: usize = 3;
const PARK: (i32, i32) = (-10000, -10000);
/// A thread re-checks once a second while the panel is up (finished transfers time out
/// without any new event).
static TICKING: AtomicBool = AtomicBool::new(false);

fn visible(views: &[TransferView]) -> usize {
    views
        .iter()
        .filter(|v| {
            v.has_card()
                && (v.state == TransferState::Active
                    || v.ended_secs_ago.is_some_and(|s| s < LINGER_SECS))
        })
        .count()
        .min(MAX_CARDS)
}

fn create(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    if let Some(w) = app.get_webview_window(LABEL) {
        return Some(w);
    }
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("transfers.html".into()))
        .title("FlowKVM transfers")
        .inner_size(WIDTH, CARD + PAD)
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
        .ok()?;
    #[cfg(windows)]
    if let Ok(h) = w.hwnd() {
        crate::halo::make_tool_window(h.0 as isize, false);
    }
    let _ = w.set_position(PhysicalPosition::new(PARK.0, PARK.1));
    Some(w)
}

/// Show, resize or park the panel for the current transfers.
pub fn update(app: &AppHandle, views: &[TransferView]) {
    let n = visible(views);
    let existing = app.get_webview_window(LABEL);
    if n == 0 {
        if let Some(w) = existing {
            let _ = w.set_position(PhysicalPosition::new(PARK.0, PARK.1));
        }
        return;
    }
    let Some(w) = create(app) else {
        return;
    };
    if !TICKING.swap(true, SeqCst) {
        let app = app.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(1));
            let views = app
                .try_state::<crate::AppState>()
                .map(|s| s.engine.transfer_views())
                .unwrap_or_default();
            if visible(&views) == 0 {
                TICKING.store(false, SeqCst);
                update(&app, &views);
                return;
            }
            update(&app, &views);
        });
    }
    let h = n as f64 * CARD + PAD;
    let _ = w.set_size(LogicalSize::new(WIDTH, h));
    // Bottom-right of the main screen's work area (above the taskbar or Dock).
    if let Ok(Some(m)) = app.primary_monitor() {
        let scale = m.scale_factor();
        let area = m.work_area();
        let (pw, ph) = ((WIDTH * scale) as i32, (h * scale) as i32);
        let margin = (12.0 * scale) as i32;
        let x = area.position.x + area.size.width as i32 - pw - margin;
        let y = area.position.y + area.size.height as i32 - ph - margin;
        let _ = w.set_position(PhysicalPosition::new(x, y));
    }
}
