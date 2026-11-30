//! Machine information, permissions and system-event polling.

use super::clipboard::{clipboard_change_count, write_clipboard};
use super::display::enumerate_monitors;
use super::ffi::*;
use crate::{
    ClipboardContent, InputDeviceInfo, MacError, MacResult, MachineInfo, ProcessSample, SysEvent,
};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn command(cmd: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(cmd).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
}

/// "macOS 15.2 (24C101)".
pub fn os_description() -> String {
    let v = command("sw_vers", &["-productVersion"]).unwrap_or_default();
    let b = command("sw_vers", &["-buildVersion"]).unwrap_or_default();
    format!("macOS {v} ({b})")
}

pub fn machine_info() -> MachineInfo {
    let name = command("scutil", &["--get", "ComputerName"])
        .or_else(|| command("hostname", &["-s"]))
        .unwrap_or_else(|| "Mac".into());
    let portable = command("pmset", &["-g", "batt"]).is_some_and(|s| s.contains("InternalBattery"));
    MachineInfo {
        name,
        os: os_description(),
        elevated: false,
        portable,
    }
}

pub fn process_sample() -> ProcessSample {
    // SAFETY: getrusage fills the struct we pass.
    let mut ru: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut ru) };
    let tv = |t: libc::timeval| t.tv_sec as u64 * 1_000_000 + t.tv_usec as u64;
    ProcessSample {
        cpu_time_us: tv(ru.ru_utime) + tv(ru.ru_stime),
        // ru_maxrss is in bytes on macOS (peak, the closest cheap figure).
        working_set_bytes: ru.ru_maxrss as u64,
        private_bytes: ru.ru_maxrss as u64,
        logical_cpus: std::thread::available_parallelism().map_or(1, |n| n.get() as u32),
    }
}

pub fn input_devices() -> Vec<InputDeviceInfo> {
    Vec::new()
}

/// No-op on macOS (displays are always reported in points).
pub fn enable_per_monitor_dpi() {}

/// Not applicable on macOS; App Nap is avoided by the app's activity assertion.
pub fn disable_power_throttling() -> bool {
    false
}

/// Ask the scheduler to treat this thread as latency-critical.
pub fn raise_current_thread_priority() {
    extern "C" {
        fn pthread_set_qos_class_self_np(qos: u32, relative: i32) -> i32;
    }
    const QOS_CLASS_USER_INTERACTIVE: u32 = 0x21;
    // SAFETY: plain call affecting only the current thread.
    unsafe {
        pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
    }
}

/// Wi-Fi tuning is Windows-only.
pub struct WifiLowLatency;

impl WifiLowLatency {
    pub fn enable() -> Option<Self> {
        None
    }
    pub fn adapters(&self) -> Vec<String> {
        Vec::new()
    }
}

/// What macOS lets FlowKVM do right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Permissions {
    /// Accessibility: needed to post (inject) input.
    pub accessibility: bool,
    /// Input Monitoring: needed to capture input with an event tap.
    pub input_monitoring: bool,
}

pub fn permissions() -> Permissions {
    // SAFETY: plain queries.
    unsafe {
        Permissions {
            accessibility: AXIsProcessTrusted(),
            input_monitoring: CGPreflightListenEventAccess(),
        }
    }
}

/// Show the system prompts for the permissions FlowKVM is missing (macOS only prompts once
/// per app; afterwards the user grants them in System Settings).
pub fn request_permissions() {
    let p = permissions();
    // SAFETY: plain calls; they only show prompts.
    unsafe {
        if !p.accessibility {
            CGRequestPostEventAccess();
        }
        if !p.input_monitoring {
            CGRequestListenEventAccess();
        }
    }
}

type Callback = Box<dyn Fn(SysEvent) + Send>;

/// Polls the clipboard counter and the display layout and reports changes. macOS has no
/// clipboard notification; a 300 ms poll of the counter is cheap.
pub struct SysEventsThread {
    stop: Arc<AtomicBool>,
    own_count: Arc<std::sync::atomic::AtomicIsize>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl SysEventsThread {
    pub fn spawn(cb: Callback) -> MacResult<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let own_count = Arc::new(std::sync::atomic::AtomicIsize::new(-1));
        let (st, own) = (stop.clone(), own_count.clone());
        let join = std::thread::Builder::new()
            .name("flowkvm-sys".into())
            .spawn(move || {
                let mut last_clip = clipboard_change_count();
                let mut last_displays = enumerate_monitors();
                let mut last_display_check = Instant::now();
                while !st.load(Relaxed) {
                    // The change counter is a cheap read: check often so copies sync at once.
                    std::thread::sleep(Duration::from_millis(100));
                    let c = clipboard_change_count();
                    if c != last_clip {
                        last_clip = c;
                        // Our own write is not a local change to send back.
                        if c != own.load(Relaxed) {
                            cb(SysEvent::ClipboardChanged);
                        }
                    }
                    if last_display_check.elapsed() >= Duration::from_secs(1) {
                        last_display_check = Instant::now();
                        let d = enumerate_monitors();
                        if d != last_displays {
                            last_displays = d;
                            cb(SysEvent::DisplayChanged);
                        }
                    }
                }
            })
            .map_err(|_| MacError::ThreadStart)?;
        Ok(Self {
            stop,
            own_count,
            join: Some(join),
        })
    }

    pub fn set_clipboard_text(&self, text: String) {
        self.set_clipboard(ClipboardContent::Text(text));
    }

    pub fn set_clipboard(&self, content: ClipboardContent) {
        if write_clipboard(content).is_ok() {
            self.own_count.store(clipboard_change_count(), Relaxed);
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
