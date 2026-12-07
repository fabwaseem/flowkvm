//! "Use a phone or tablet as a screen": pictures of one of this PC's monitors, made small
//! enough for the phone, and where a touch on the phone lands on that monitor.
//!
//! Any monitor can be shown; a virtual display driver (a monitor that doesn't exist) makes it
//! an extra screen that only the phone shows.

/// A monitor's picture as JPEG, at most `max_w` × `max_h` (keeping its shape).
pub fn frame(
    platform: &dyn crate::platform::Platform,
    mon: &flowkvm_protocol::MonitorInfo,
    max_w: u32,
    max_h: u32,
    quality: u8,
) -> Option<Vec<u8>> {
    let bgra = platform.capture_rect(mon.x, mon.y, mon.width, mon.height)?;
    let (w, h) = fit(mon.width, mon.height, max_w.max(64), max_h.max(64));
    let rgb = scale_bgra_to_rgb(&bgra, mon.width, mon.height, w, h);
    let mut out = Vec::with_capacity(rgb.len() / 8);
    jpeg_encoder::Encoder::new(&mut out, quality.clamp(30, 95))
        .encode(&rgb, w as u16, h as u16, jpeg_encoder::ColorType::Rgb)
        .ok()?;
    Some(out)
}

/// The largest size with the monitor's shape inside `max_w` × `max_h` (never larger than the
/// monitor, at most 65535 for JPEG).
pub fn fit(w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    let s = (max_w as f64 / w as f64)
        .min(max_h as f64 / h as f64)
        .min(1.0);
    let fw = ((w as f64 * s).round() as u32).clamp(1, 65_535);
    let fh = ((h as f64 * s).round() as u32).clamp(1, 65_535);
    (fw, fh)
}

/// Shrink a BGRA picture to `dw` × `dh` RGB, averaging the pixels each one covers.
pub fn scale_bgra_to_rgb(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let (sw, sh, dw, dh) = (sw as usize, sh as usize, dw as usize, dh as usize);
    let mut out = Vec::with_capacity(dw * dh * 3);
    for dy in 0..dh {
        let y0 = dy * sh / dh;
        let y1 = ((dy + 1) * sh / dh).max(y0 + 1).min(sh);
        for dx in 0..dw {
            let x0 = dx * sw / dw;
            let x1 = ((dx + 1) * sw / dw).max(x0 + 1).min(sw);
            // Up to 4 × 4 samples per pixel: enough to keep text readable, cheap enough at 15 fps.
            let (stx, sty) = ((x1 - x0).div_ceil(4), (y1 - y0).div_ceil(4));
            let (mut b, mut g, mut r, mut n) = (0u32, 0u32, 0u32, 0u32);
            for y in (y0..y1).step_by(sty.max(1)) {
                let row = y * sw * 4;
                for x in (x0..x1).step_by(stx.max(1)) {
                    let i = row + x * 4;
                    b += u32::from(src[i]);
                    g += u32::from(src[i + 1]);
                    r += u32::from(src[i + 2]);
                    n += 1;
                }
            }
            let n = n.max(1);
            out.extend_from_slice(&[(r / n) as u8, (g / n) as u8, (b / n) as u8]);
        }
    }
    out
}

/// Where a touch at `(fx, fy)` (0–1 across the picture) is on the monitor, in desktop units.
pub fn touch_point(mon: &flowkvm_protocol::MonitorInfo, fx: f64, fy: f64) -> (i32, i32) {
    let fx = fx.clamp(0.0, 1.0);
    let fy = fy.clamp(0.0, 1.0);
    let x = mon.x + (fx * (mon.width.saturating_sub(1)) as f64).round() as i32;
    let y = mon.y + (fy * (mon.height.saturating_sub(1)) as f64).round() as i32;
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_inside_and_keeps_the_shape() {
        assert_eq!(fit(1920, 1080, 1280, 1280), (1280, 720));
        assert_eq!(fit(1920, 1080, 800, 300), (533, 300));
        assert_eq!(fit(800, 600, 2000, 2000), (800, 600), "never larger");
    }

    #[test]
    fn scaling_averages_and_turns_bgra_into_rgb() {
        // 2 × 2 picture: blue, red / red, blue → 1 × 1 purple.
        let px = |b: u8, g: u8, r: u8| [b, g, r, 255];
        let mut src = Vec::new();
        for p in [px(255, 0, 0), px(0, 0, 255), px(0, 0, 255), px(255, 0, 0)] {
            src.extend_from_slice(&p);
        }
        assert_eq!(scale_bgra_to_rgb(&src, 2, 2, 1, 1), vec![127, 0, 127]);
        assert_eq!(scale_bgra_to_rgb(&src, 2, 2, 2, 2)[..3], [0, 0, 255]);
    }

    #[test]
    fn touches_land_on_the_monitor() {
        let m = flowkvm_protocol::MonitorInfo {
            id: "2".into(),
            x: 1920,
            y: 0,
            width: 1280,
            height: 800,
            dpi: 96,
            primary: false,
        };
        assert_eq!(touch_point(&m, 0.0, 0.0), (1920, 0));
        assert_eq!(touch_point(&m, 1.0, 1.0), (1920 + 1279, 799));
        assert_eq!(touch_point(&m, 2.0, -1.0), (1920 + 1279, 0));
    }
}
