//! Device status shown on the other PCs (battery), network adapters for Wake-on-LAN, and
//! locking the screen.

use flowkvm_input_windows::PowerStatus;

fn command(cmd: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(cmd).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

/// Parse `pmset -g batt`.
pub fn parse_pmset(s: &str) -> Option<PowerStatus> {
    let line = s.lines().find(|l| l.contains("InternalBattery"))?;
    let pct = line.split('\t').nth(1).unwrap_or(line);
    let percent: u8 = pct
        .split('%')
        .next()?
        .trim()
        .rsplit(' ')
        .next()?
        .parse()
        .ok()?;
    let ac = s.lines().next().is_some_and(|l| l.contains("AC Power"));
    Some(PowerStatus {
        percent: percent.min(100),
        charging: ac,
    })
}

/// Battery level and charging state; `None` without a battery.
pub fn power_status() -> Option<PowerStatus> {
    parse_pmset(&command("pmset", &["-g", "batt"])?)
}

/// Name of the connected Wi-Fi network (may be hidden without Location access).
pub fn wifi_name() -> Option<String> {
    let s = command("networksetup", &["-getairportnetwork", "en0"])?;
    let name = s.trim().strip_prefix("Current Wi-Fi Network: ")?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// Wi-Fi signal quality. Not read on macOS (the tools for it need administrator rights).
pub fn wifi_signal() -> Option<u8> {
    None
}

fn parse_mac(s: &str) -> Option<[u8; 6]> {
    let parts: Vec<u8> = s
        .split(':')
        .filter_map(|h| u8::from_str_radix(h, 16).ok())
        .collect();
    let m: [u8; 6] = parts.try_into().ok()?;
    (m != [0; 6]).then_some(m)
}

/// Parse `ifconfig`: Ethernet addresses of active interfaces.
pub fn parse_ifconfig(s: &str) -> Vec<[u8; 6]> {
    let mut out = Vec::new();
    let mut ether: Option<[u8; 6]> = None;
    let mut active = false;
    let flush = |ether: &mut Option<[u8; 6]>, active: &mut bool, out: &mut Vec<[u8; 6]>| {
        if let (Some(m), true) = (ether.take(), *active) {
            if !out.contains(&m) {
                out.push(m);
            }
        }
        *active = false;
    };
    for line in s.lines() {
        if !line.starts_with(['\t', ' ']) {
            flush(&mut ether, &mut active, &mut out);
            continue;
        }
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("ether ") {
            ether = parse_mac(rest.split_whitespace().next().unwrap_or(""));
        } else if t == "status: active" {
            active = true;
        }
    }
    flush(&mut ether, &mut active, &mut out);
    out
}

/// Hardware addresses of the network adapters that are up (for Wake-on-LAN).
pub fn mac_addresses() -> Vec<[u8; 6]> {
    command("ifconfig", &[])
        .map(|s| parse_ifconfig(&s))
        .unwrap_or_default()
}

/// Turn the display on (declares user activity for a moment).
pub fn wake_display() {
    let _ = std::process::Command::new("caffeinate")
        .args(["-u", "-t", "1"])
        .spawn();
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state: i32, event_type: u32) -> f64;
    fn CGMainDisplayID() -> u32;
    fn CGDisplayIsAsleep(display: u32) -> u32;
}

/// The screen is asleep or the screen saver is running.
pub fn screen_resting() -> bool {
    // SAFETY: plain queries.
    if unsafe { CGDisplayIsAsleep(CGMainDisplayID()) } != 0 {
        return true;
    }
    std::process::Command::new("pgrep")
        .args(["-x", "ScreenSaverEngine"])
        .stdout(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Turn the screen off now.
pub fn screen_off() -> bool {
    command("pmset", &["displaysleepnow"]).is_some()
}

/// Milliseconds since the last keyboard or mouse input.
pub fn idle_ms() -> Option<u64> {
    // kCGEventSourceStateHIDSystemState = 1, kCGAnyInputEventType = ~0.
    // SAFETY: plain query.
    let s = unsafe { CGEventSourceSecondsSinceLastEventType(1, u32::MAX) };
    (s.is_finite() && s >= 0.0).then_some((s * 1000.0) as u64)
}

/// How this Mac captures and injects input (shown in Diagnostics).
pub fn backend_name() -> String {
    "macOS: event tap (capture), CGEvent (control)".into()
}

/// Lock the screen (like Control+Command+Q).
pub fn lock_screen() -> bool {
    // SAFETY: dlopen/dlsym with NUL-terminated names; the function takes no arguments.
    unsafe {
        let lib = libc::dlopen(
            c"/System/Library/PrivateFrameworks/login.framework/Versions/Current/login".as_ptr(),
            libc::RTLD_LAZY,
        );
        if !lib.is_null() {
            let f = libc::dlsym(lib, c"SACLockScreenImmediate".as_ptr());
            if !f.is_null() {
                let f: extern "C" fn() -> i32 = std::mem::transmute(f);
                f();
                return true;
            }
        }
    }
    command("pmset", &["displaysleepnow"]).is_some()
}

/// Sleep (1), restart (2) or shut down (3) this Mac.
pub fn power_action(action: u8) -> bool {
    match action {
        1 => command("pmset", &["sleepnow"]).is_some(),
        2 => command(
            "osascript",
            &["-e", "tell application \"System Events\" to restart"],
        )
        .is_some(),
        3 => command(
            "osascript",
            &["-e", "tell application \"System Events\" to shut down"],
        )
        .is_some(),
        _ => false,
    }
}

/// The app in front ("Photoshop"), from `lsappinfo`.
pub fn foreground_app() -> Option<String> {
    let front = command("lsappinfo", &["front"])?;
    let info = command("lsappinfo", &["info", "-only", "name", front.trim()])?;
    // "LSDisplayName"="Safari"  or  "name"="Safari"
    let name = info.rsplit('=').next()?.trim().trim_matches('"').trim();
    flowkvm_input_windows::app_name(name)
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> *const std::ffi::c_void;
    fn CGRectMakeWithDictionaryRepresentation(
        dict: *const std::ffi::c_void,
        rect: *mut super::ffi::CGRect,
    ) -> bool;
    static kCGWindowLayer: *const std::ffi::c_void;
    static kCGWindowBounds: *const std::ffi::c_void;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFArrayGetCount(a: *const std::ffi::c_void) -> isize;
    fn CFArrayGetValueAtIndex(a: *const std::ffi::c_void, i: isize) -> *const std::ffi::c_void;
    fn CFDictionaryGetValue(
        d: *const std::ffi::c_void,
        key: *const std::ffi::c_void,
    ) -> *const std::ffi::c_void;
    fn CFNumberGetValue(
        n: *const std::ffi::c_void,
        kind: isize,
        out: *mut std::ffi::c_void,
    ) -> bool;
}

/// A full-screen app is in front: the frontmost ordinary window covers a whole display
/// (games, videos, presentations, apps in full-screen mode).
pub fn foreground_is_fullscreen() -> bool {
    use super::ffi::{CFRelease, CGDisplayBounds, CGGetActiveDisplayList, CGRect};
    // kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements.
    const OPTIONS: u32 = 1 | 16;
    const K_CF_NUMBER_SINT32: isize = 3;
    // SAFETY: Core Foundation objects from a Copy call are released; Get calls borrow from it.
    unsafe {
        let list = CGWindowListCopyWindowInfo(OPTIONS, 0);
        if list.is_null() {
            return false;
        }
        let mut ids = [0u32; 16];
        let mut n = 0u32;
        let displays: Vec<CGRect> =
            if CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut n) == 0 {
                ids[..n as usize]
                    .iter()
                    .map(|&d| CGDisplayBounds(d))
                    .collect()
            } else {
                Vec::new()
            };
        let mut full = false;
        // Windows come front to back; the first ordinary one (layer 0) is the app in front.
        for i in 0..CFArrayGetCount(list) {
            let w = CFArrayGetValueAtIndex(list, i);
            let mut layer: i32 = -1;
            let l = CFDictionaryGetValue(w, kCGWindowLayer);
            if l.is_null()
                || !CFNumberGetValue(l, K_CF_NUMBER_SINT32, (&mut layer as *mut i32).cast())
            {
                continue;
            }
            if layer != 0 {
                continue;
            }
            let b = CFDictionaryGetValue(w, kCGWindowBounds);
            let mut r = CGRect::default();
            if !b.is_null() && CGRectMakeWithDictionaryRepresentation(b, &mut r) {
                full = displays.iter().any(|d| {
                    r.origin.x <= d.origin.x
                        && r.origin.y <= d.origin.y
                        && r.origin.x + r.size.width >= d.origin.x + d.size.width
                        && r.origin.y + r.size.height >= d.origin.y + d.size.height
                });
            }
            break;
        }
        CFRelease(list);
        full
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_pmset_and_ifconfig() {
        let b = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=4653155)\t76%; discharging; 4:12 remaining present: true\n";
        assert_eq!(
            parse_pmset(b),
            Some(PowerStatus {
                percent: 76,
                charging: false
            })
        );
        assert!(parse_pmset("Now drawing from 'AC Power'\n").is_none());
        let i = "lo0: flags=8049<UP>\n\tinet 127.0.0.1\nen0: flags=8863<UP>\n\tether a4:83:e7:01:02:03\n\tstatus: active\nen1: flags=8863<UP>\n\tether a4:83:e7:0a:0b:0c\n\tstatus: inactive\n";
        assert_eq!(parse_ifconfig(i), vec![[0xa4, 0x83, 0xe7, 1, 2, 3]]);
    }
}
