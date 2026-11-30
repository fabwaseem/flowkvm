//! Machine information and system-event polling.

use super::clipboard::{clipboard_fingerprint, write_clipboard};
use super::display::enumerate_monitors;
use crate::{
    ClipboardContent, InputDeviceInfo, LinuxError, LinuxResult, MachineInfo, ProcessSample,
    SysEvent,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn os_release_name() -> Option<String> {
    let s = std::fs::read_to_string("/etc/os-release").ok()?;
    s.lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map(|v| v.trim_matches('"').to_string())
}

/// "Ubuntu 24.04.1 LTS (Wayland)".
pub fn os_description() -> String {
    let name = os_release_name().unwrap_or_else(|| "Linux".into());
    let session = match super::session() {
        super::Session::X11 => "X11",
        super::Session::Wayland => "Wayland",
        super::Session::Other => "no desktop",
    };
    format!("{name} ({session})")
}

fn hostname() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: gethostname writes at most buf.len() bytes.
    if unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0 {
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        if let Ok(s) = std::str::from_utf8(&buf[..end]) {
            if !s.is_empty() {
                return s.to_string();
            }
        }
    }
    "Linux PC".into()
}

fn has_battery() -> bool {
    std::fs::read_dir("/sys/class/power_supply").is_ok_and(|d| {
        d.flatten().any(|e| {
            std::fs::read_to_string(e.path().join("type")).is_ok_and(|t| t.trim() == "Battery")
        })
    })
}

pub fn machine_info() -> MachineInfo {
    MachineInfo {
        name: hostname(),
        os: os_description(),
        // SAFETY: plain call.
        elevated: unsafe { libc::geteuid() } == 0,
        portable: has_battery(),
    }
}

pub fn process_sample() -> ProcessSample {
    // SAFETY: plain calls.
    let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as u64;
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(1) as u64;
    let cpu = std::fs::read_to_string("/proc/self/stat")
        .ok()
        .and_then(|s| {
            // Fields after the parenthesised command name; utime and stime are 14 and 15.
            let rest = &s[s.rfind(')')? + 2..];
            let f: Vec<&str> = rest.split_whitespace().collect();
            Some(f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?)
        })
        .unwrap_or(0);
    let rss = std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok())
        .unwrap_or(0);
    ProcessSample {
        cpu_time_us: cpu * 1_000_000 / ticks,
        working_set_bytes: rss * page,
        private_bytes: rss * page,
        logical_cpus: std::thread::available_parallelism().map_or(1, |n| n.get() as u32),
    }
}

pub fn input_devices() -> Vec<InputDeviceInfo> {
    Vec::new()
}

pub fn enable_per_monitor_dpi() {}

pub fn disable_power_throttling() -> bool {
    false
}

/// Lower the thread's nice value if allowed (it isn't for normal users; harmless then).
pub fn raise_current_thread_priority() {
    // SAFETY: affects only the calling thread.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, -5);
    }
}

pub struct WifiLowLatency;

impl WifiLowLatency {
    pub fn enable() -> Option<Self> {
        None
    }
    pub fn adapters(&self) -> Vec<String> {
        Vec::new()
    }
}

type Callback = Box<dyn Fn(SysEvent) + Send>;

/// Polls the clipboard and the monitor layout (Linux has no portable change notification).
pub struct SysEventsThread {
    stop: Arc<AtomicBool>,
    own: Arc<AtomicU64>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl SysEventsThread {
    pub fn spawn(cb: Callback) -> LinuxResult<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let own = Arc::new(AtomicU64::new(0));
        let (st, ow) = (stop.clone(), own.clone());
        let join = std::thread::Builder::new()
            .name("flowkvm-sys".into())
            .spawn(move || {
                let mut last_clip = clipboard_fingerprint();
                let mut last_displays = enumerate_monitors();
                let mut last_display_check = Instant::now();
                while !st.load(Relaxed) {
                    std::thread::sleep(Duration::from_millis(250));
                    let c = clipboard_fingerprint();
                    if c != last_clip {
                        last_clip = c;
                        if c != ow.load(Relaxed) {
                            cb(SysEvent::ClipboardChanged);
                        }
                    }
                    if last_display_check.elapsed() >= Duration::from_secs(2) {
                        last_display_check = Instant::now();
                        let d = enumerate_monitors();
                        if d != last_displays {
                            last_displays = d;
                            cb(SysEvent::DisplayChanged);
                        }
                    }
                }
            })
            .map_err(|_| LinuxError::ThreadStart)?;
        Ok(Self {
            stop,
            own,
            join: Some(join),
        })
    }

    pub fn set_clipboard_text(&self, text: String) {
        self.set_clipboard(ClipboardContent::Text(text));
    }

    pub fn set_clipboard(&self, content: ClipboardContent) {
        if write_clipboard(content).is_ok() {
            self.own.store(clipboard_fingerprint(), Relaxed);
        }
    }
}

impl Drop for SysEventsThread {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}
