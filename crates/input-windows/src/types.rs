use flowkvm_protocol::{MouseButton, WheelAxis};
use serde::Serialize;

/// Value placed in `dwExtraInfo` of every input FlowKVM injects ("FKVM").
pub const FLOWKVM_EXTRA_INFO: usize = 0x464B_564D;

/// A mouse event as seen by the low-level hook (physical pixels, virtual-desktop coords).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawMouse {
    Move {
        x: i32,
        y: i32,
    },
    Button {
        button: MouseButton,
        down: bool,
        x: i32,
        y: i32,
    },
    Wheel {
        axis: WheelAxis,
        delta: i32,
        x: i32,
        y: i32,
    },
}

/// A keyboard event as seen by the low-level hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawKey {
    pub vk: u16,
    pub scan: u16,
    pub extended: bool,
    pub up: bool,
}

/// Callbacks executed on the hook thread. Implementations must be fast and non-blocking:
/// Windows removes hooks that exceed `LowLevelHooksTimeout`.
pub trait HookHandler: 'static {
    /// Return `true` to suppress the event locally.
    fn on_mouse(&mut self, ev: RawMouse) -> bool;
    /// Return `true` to suppress the event locally.
    fn on_key(&mut self, ev: RawKey) -> bool;
    /// A key already converted to a HID code (macOS and Linux capture). `None` for a key with
    /// no HID code. Return `true` to suppress the event locally.
    fn on_hid_key(&mut self, code: Option<flowkvm_protocol::KeyCode>, up: bool) -> bool {
        let _ = (code, up);
        false
    }
    /// Another PC has control right now (capture backends that must grab input, like X11,
    /// grab while this is true).
    fn is_remote(&self) -> bool {
        false
    }
    /// Relative pointer motion while another PC has control (backends that can't report
    /// positions then, like Wayland's InputCapture). Return `true` when it was used.
    fn on_mouse_delta(&mut self, dx: i32, dy: i32) -> bool {
        let _ = (dx, dy);
        false
    }
    /// The system ended the capture by itself: control comes back to this PC.
    fn on_capture_lost(&mut self) {}
    /// Another thread called [`HookWaker::wake`]; process pending commands.
    fn on_wake(&mut self);
    /// Periodic tick (~100 ms) for housekeeping such as snapshots and timeouts.
    fn on_tick(&mut self);
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct HookStats {
    pub mouse_events: u64,
    pub key_events: u64,
    pub injected_ignored: u64,
    pub reinstalls: u64,
    pub handler_panics: u64,
    /// Longest observed callback duration in microseconds.
    pub max_callback_us: u64,
}

/// Files offered on the clipboard whose bytes are fetched only when they are pasted
/// ("virtual files"). The platform asks for one entry's data when an app reads it.
pub trait VirtualSource: Send + Sync {
    /// A reader over the data of entry `index` (a file, not a folder). Blocking.
    fn open(&self, index: usize) -> Box<dyn std::io::Read + Send>;
}

/// One entry of a virtual file list: relative path with '/' separators, size, folder flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualEntry {
    pub path: String,
    pub size: u64,
    pub dir: bool,
}

/// What the clipboard holds, in the forms FlowKVM can move between PCs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardContent {
    Text(String),
    /// Text with formatting (an HTML fragment), as copied from a browser or Word.
    Html {
        text: String,
        html: String,
    },
    /// A picture as PNG, plus any text copied with it (spreadsheets put both on the clipboard).
    Image {
        png: Vec<u8>,
        text: Option<String>,
    },
    /// Files and folders (Explorer "Copy").
    Files(Vec<std::path::PathBuf>),
}

/// What [`ClipboardContent`] reading may return, and how big it may be.
#[derive(Debug, Clone, Copy)]
pub struct ClipLimits {
    pub max_text_bytes: usize,
    /// Largest PNG to produce; bigger pictures are skipped.
    pub max_image_bytes: usize,
    pub images: bool,
    pub files: bool,
}

/// Events from the system-events window thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SysEvent {
    DisplayChanged,
    Suspending,
    Resumed,
    ClipboardChanged,
    SessionLocked,
    SessionUnlocked,
}

/// Battery level of a laptop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct PowerStatus {
    /// 0-100.
    pub percent: u8,
    /// Plugged in.
    pub charging: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct MachineInfo {
    pub name: String,
    pub os: String,
    pub elevated: bool,
    /// Has a system battery (laptop/tablet). Used to show the right device icon.
    pub portable: bool,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct ProcessSample {
    /// Total CPU time (user + kernel) in microseconds.
    pub cpu_time_us: u64,
    pub working_set_bytes: u64,
    pub private_bytes: u64,
    pub logical_cpus: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct InputDeviceInfo {
    pub kind: String,
    pub name: String,
}

/// A program's name from its path, the way people know it: no folder, no ".exe" / ".app",
/// lower case ("C:\Program Files\Adobe\Photoshop.exe" → "photoshop").
pub fn app_name(path: &str) -> Option<String> {
    let file = path.rsplit(['/', '\\']).next()?.trim();
    let lower = file.to_lowercase();
    let name = lower
        .strip_suffix(".exe")
        .or_else(|| lower.strip_suffix(".app"))
        .unwrap_or(&lower);
    (!name.is_empty()).then(|| name.to_string())
}

/// One of `wanted` ("Photoshop", "game.exe", …) is the app `name` (as [`app_name`] gives).
pub fn app_listed(wanted: &[String], name: &str) -> bool {
    wanted
        .iter()
        .filter_map(|w| app_name(w))
        .any(|w| w == name.to_lowercase())
}

#[cfg(test)]
mod app_name_tests {
    use super::*;

    #[test]
    fn names_programs_like_people_do() {
        assert_eq!(
            app_name(r"C:\Program Files\Adobe\Photoshop.exe").as_deref(),
            Some("photoshop")
        );
        assert_eq!(app_name("/usr/bin/gimp-2.10").as_deref(), Some("gimp-2.10"));
        assert_eq!(app_name("Safari").as_deref(), Some("safari"));
        assert!(app_listed(
            &["Photoshop.exe".into(), " ".into()],
            "photoshop"
        ));
        assert!(app_listed(&["Safari".into()], "Safari"));
        assert!(!app_listed(&["code".into()], "photoshop"));
    }
}
