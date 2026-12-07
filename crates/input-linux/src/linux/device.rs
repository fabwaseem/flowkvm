//! Device status shown on the other PCs (battery, Wi-Fi signal), network adapters for
//! Wake-on-LAN, and locking the screen.

use flowkvm_input_windows::PowerStatus;
use std::fs;

fn read(p: &std::path::Path) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

/// Battery level and charging state; `None` without a battery.
pub fn power_status() -> Option<PowerStatus> {
    let mut bat = None;
    let mut ac = false;
    for e in fs::read_dir("/sys/class/power_supply").ok()?.flatten() {
        let p = e.path();
        match read(&p.join("type")).as_deref() {
            Some("Battery") if bat.is_none() => {
                let Some(pct) = read(&p.join("capacity")).and_then(|c| c.parse::<u8>().ok()) else {
                    continue;
                };
                let st = read(&p.join("status")).unwrap_or_default();
                bat = Some((pct.min(100), st == "Charging" || st == "Full"));
            }
            Some("Mains") => ac |= read(&p.join("online")).as_deref() == Some("1"),
            _ => {}
        }
    }
    bat.map(|(percent, charging)| PowerStatus {
        percent,
        charging: charging || ac,
    })
}

/// Parse `/proc/net/wireless`: link quality out of 70, as 0-100.
pub fn parse_wireless(s: &str) -> Option<u8> {
    s.lines()
        .skip(2)
        .filter_map(|l| {
            let q: f32 = l
                .split_whitespace()
                .nth(2)?
                .trim_end_matches('.')
                .parse()
                .ok()?;
            Some(((q / 70.0) * 100.0).clamp(0.0, 100.0) as u8)
        })
        .max()
}

/// Name of the connected Wi-Fi network.
pub fn wifi_name() -> Option<String> {
    let out = std::process::Command::new("iwgetid")
        .arg("-r")
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !s.is_empty()).then_some(s)
}

/// Signal quality (0-100) of the connected Wi-Fi network; `None` when not on Wi-Fi.
pub fn wifi_signal() -> Option<u8> {
    parse_wireless(&fs::read_to_string("/proc/net/wireless").ok()?)
}

/// Hardware addresses of the network adapters that are up (for Wake-on-LAN).
pub fn mac_addresses() -> Vec<[u8; 6]> {
    let mut out = Vec::new();
    let Ok(dir) = fs::read_dir("/sys/class/net") else {
        return out;
    };
    for e in dir.flatten() {
        let p = e.path();
        if e.file_name() == "lo" || read(&p.join("operstate")).as_deref() != Some("up") {
            continue;
        }
        let Some(a) = read(&p.join("address")) else {
            continue;
        };
        let parts: Vec<u8> = a
            .split(':')
            .filter_map(|h| u8::from_str_radix(h, 16).ok())
            .collect();
        if let Ok(m) = <[u8; 6]>::try_from(parts) {
            if m != [0; 6] && !out.contains(&m) {
                out.push(m);
            }
        }
    }
    out
}

/// Turn the display on (X11 power saving).
pub fn wake_display() {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_some() {
        let _ = std::process::Command::new("xset")
            .args(["dpms", "force", "on"])
            .spawn();
        let _ = std::process::Command::new("xset")
            .args(["s", "reset"])
            .spawn();
    }
    // GNOME and KDE (X11 and Wayland): count as the user being active.
    for (dest, path) in [
        ("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver"),
        (
            "org.freedesktop.ScreenSaver",
            "/org/freedesktop/ScreenSaver",
        ),
    ] {
        let _ = std::process::Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                dest,
                "--object-path",
                path,
                "--method",
                &format!("{dest}.SimulateUserActivity"),
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

/// Time since the last input isn't read on Linux yet.
pub fn idle_ms() -> Option<u64> {
    None
}

/// How this PC captures and injects input (shown in Diagnostics).
pub fn backend_name() -> String {
    match super::session() {
        super::Session::X11 => "Linux X11: XInput2 (capture), XTest (control)".into(),
        super::Session::Wayland => {
            "Linux Wayland: uinput (control); sharing this PC's keyboard needs X11 for now".into()
        }
        super::Session::Other => "Linux (no desktop session found): uinput (control)".into(),
    }
}

/// Lock the screen.
pub fn lock_screen() -> bool {
    let run = |cmd: &str, args: &[&str]| {
        std::process::Command::new(cmd)
            .args(args)
            .status()
            .is_ok_and(|s| s.success())
    };
    run("loginctl", &["lock-session"]) || run("xdg-screensaver", &["lock"])
}

/// A full-screen window is in front (X11: the active window has _NET_WM_STATE_FULLSCREEN;
/// Wayland: as the desktop's helper reports it, see [`super::shell`]).
pub fn foreground_is_fullscreen() -> bool {
    if super::session() == super::Session::Wayland {
        return super::shell::fullscreen();
    }
    if super::session() != super::Session::X11 {
        return false;
    }
    fullscreen_x11().unwrap_or(false)
}

/// Sleep (1), restart (2) or shut down (3) this PC (systemd).
pub fn power_action(action: u8) -> bool {
    let verb = match action {
        1 => "suspend",
        2 => "reboot",
        3 => "poweroff",
        _ => return false,
    };
    std::process::Command::new("systemctl")
        .arg(verb)
        .status()
        .is_ok_and(|s| s.success())
}

/// The program of the window in front ("gimp"). X11 only (the window's _NET_WM_PID).
pub fn foreground_app() -> Option<String> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    if super::session() == super::Session::Wayland {
        return super::shell::app();
    }
    if super::session() != super::Session::X11 {
        return None;
    }
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(screen)?.root;
    let atom = |name: &[u8]| -> Option<u32> {
        Some(conn.intern_atom(false, name).ok()?.reply().ok()?.atom)
    };
    let (active, pid_atom) = (atom(b"_NET_ACTIVE_WINDOW")?, atom(b"_NET_WM_PID")?);
    let w = conn
        .get_property(false, root, active, AtomEnum::WINDOW, 0, 1)
        .ok()?
        .reply()
        .ok()?
        .value32()?
        .next()?;
    if w == 0 {
        return None;
    }
    let pid = conn
        .get_property(false, w, pid_atom, AtomEnum::CARDINAL, 0, 1)
        .ok()?
        .reply()
        .ok()?
        .value32()?
        .next()?;
    let exe = std::fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    flowkvm_input_windows::app_name(&exe.to_string_lossy())
}

fn fullscreen_x11() -> Option<bool> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots.get(screen)?.root;
    let atom = |name: &[u8]| -> Option<u32> {
        Some(conn.intern_atom(false, name).ok()?.reply().ok()?.atom)
    };
    let (active, state, full) = (
        atom(b"_NET_ACTIVE_WINDOW")?,
        atom(b"_NET_WM_STATE")?,
        atom(b"_NET_WM_STATE_FULLSCREEN")?,
    );
    let w = conn
        .get_property(false, root, active, AtomEnum::WINDOW, 0, 1)
        .ok()?
        .reply()
        .ok()?
        .value32()?
        .next()?;
    if w == 0 {
        return Some(false);
    }
    let st = conn
        .get_property(false, w, state, AtomEnum::ATOM, 0, 32)
        .ok()?
        .reply()
        .ok()?;
    let found = st.value32()?.any(|a| a == full);
    Some(found)
}

fn screensaver_call(method: &str, args: &[&str]) -> Option<String> {
    for (dest, path) in [
        (
            "org.freedesktop.ScreenSaver",
            "/org/freedesktop/ScreenSaver",
        ),
        ("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver"),
    ] {
        let out = std::process::Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                dest,
                "--object-path",
                path,
                "--method",
                &format!("{dest}.{method}"),
            ])
            .args(args)
            .stderr(std::process::Stdio::null())
            .output();
        if let Ok(o) = out {
            if o.status.success() {
                return Some(String::from_utf8_lossy(&o.stdout).into_owned());
            }
        }
    }
    None
}

/// The desktop's screen saver (blank screen) is on.
pub fn screen_resting() -> bool {
    screensaver_call("GetActive", &[]).is_some_and(|s| s.contains("true"))
}

/// Turn the screen off now: X11 power saving, else the desktop's screen saver.
pub fn screen_off() -> bool {
    if std::env::var_os("WAYLAND_DISPLAY").is_none()
        && std::env::var_os("DISPLAY").is_some()
        && std::process::Command::new("xset")
            .args(["dpms", "force", "off"])
            .status()
            .is_ok_and(|s| s.success())
    {
        return true;
    }
    screensaver_call("SetActive", &["true"]).is_some()
}

/// The pixels of the desktop rectangle `(x, y, w, h)` as BGRA rows from the top (X11; under
/// Wayland apps can't read the screen without asking each time).
pub fn capture_rect(x: i32, y: i32, w: u32, h: u32) -> Option<Vec<u8>> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, ImageFormat};
    if super::session() != super::Session::X11 || w == 0 || h == 0 || w > 16_384 || h > 16_384 {
        return None;
    }
    let (conn, screen) = x11rb::connect(None).ok()?;
    let s = conn.setup().roots.get(screen)?;
    if s.root_depth != 24 && s.root_depth != 32 {
        return None;
    }
    let img = conn
        .get_image(
            ImageFormat::Z_PIXMAP,
            s.root,
            i16::try_from(x).ok()?,
            i16::try_from(y).ok()?,
            u16::try_from(w).ok()?,
            u16::try_from(h).ok()?,
            !0,
        )
        .ok()?
        .reply()
        .ok()?;
    // 24-bit depth is stored as 32 bits per pixel, blue first (little-endian servers).
    (img.data.len() == w as usize * h as usize * 4).then_some(img.data)
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_wireless_quality() {
        let s = "Inter-| sta-|   Quality        |   Discarded packets\n face | tus | link level noise |  nwid  crypt\n wlan0: 0000   56.  -54.  -256        0      0\n";
        assert_eq!(super::parse_wireless(s), Some(80));
        assert_eq!(super::parse_wireless(""), None);
    }
}
