//! Tray icon that shows where the pointer is: the plain icon while this PC has it, a green dot
//! while another PC has it, and an amber dot while "Stay on this PC" is on.

use crate::AppState;
use tauri::image::Image;

pub(crate) struct Icons {
    plain: Option<Image<'static>>,
    remote: Option<Image<'static>>,
    stay: Option<Image<'static>>,
}

const GREEN: [u8; 3] = [0x22, 0xC5, 0x5E];
const AMBER: [u8; 3] = [0xF5, 0x9E, 0x0B];

/// The icon with a colored dot (white ring) in the bottom-right corner.
fn with_dot(base: &Image<'_>, color: [u8; 3]) -> Image<'static> {
    let (w, h) = (base.width(), base.height());
    let mut px = base.rgba().to_vec();
    let r = w.min(h) as f32 * 0.25;
    let (cx, cy) = (w as f32 - r - 0.5, h as f32 - r - 0.5);
    for y in 0..h {
        for x in 0..w {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let i = ((y * w + x) * 4) as usize;
            if d <= r - r * 0.28 {
                px[i..i + 3].copy_from_slice(&color);
                px[i + 3] = 255;
            } else if d <= r {
                px[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
    }
    Image::new_owned(px, w, h)
}

impl Icons {
    pub(crate) fn new(base: Option<&Image<'_>>) -> Self {
        Self {
            plain: base.map(|b| Image::new_owned(b.rgba().to_vec(), b.width(), b.height())),
            remote: base.map(|b| with_dot(b, GREEN)),
            stay: base.map(|b| with_dot(b, AMBER)),
        }
    }
}

/// Show who has the pointer: `owner` is empty while this PC has it.
pub(crate) fn show_owner(s: &AppState, owner: &str, stay: bool) {
    let app = s.tray_switch.app_handle();
    let Some(tray) = app.tray_by_id("flowkvm") else {
        return;
    };
    let (icon, tip) = if !owner.is_empty() {
        (
            &s.tray_icons.remote,
            format!("FlowKVM: {owner} has the pointer"),
        )
    } else if stay {
        (
            &s.tray_icons.stay,
            "FlowKVM: staying on this PC".to_string(),
        )
    } else {
        (&s.tray_icons.plain, "FlowKVM".to_string())
    };
    if let Some(i) = icon {
        let _ = tray.set_icon(Some(i.clone()));
    }
    let _ = tray.set_tooltip(Some(tip));
}
