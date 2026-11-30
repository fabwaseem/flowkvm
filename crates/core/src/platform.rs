//! Platform services used by the engine. The Windows implementation wires the real hooks,
//! SendInput, monitors and clipboard; tests use [`FakePlatform`].

use crate::injector::InputSink;
use crate::router::{RouterCommand, RouterShared};
use flowkvm_input_windows::{MachineInfo, ProcessSample, SysEvent};
use flowkvm_protocol::MonitorInfo;
use std::sync::Arc;

/// Sends commands to the router living on the hook thread.
pub trait RouterSink: Send + Sync {
    fn send(&self, cmd: RouterCommand);
}

pub type SysEventCallback = Box<dyn Fn(SysEvent) + Send + Sync>;

pub trait Platform: Send + Sync {
    fn monitors(&self) -> Vec<MonitorInfo>;
    fn machine_info(&self) -> MachineInfo;
    fn clipboard_read(&self, max_bytes: usize) -> Option<String>;
    fn clipboard_write(&self, text: String);
    /// Read text, a picture or a file list from the clipboard.
    fn clipboard_read_content(
        &self,
        limits: flowkvm_input_windows::ClipLimits,
    ) -> Option<flowkvm_input_windows::ClipboardContent> {
        self.clipboard_read(limits.max_text_bytes)
            .map(flowkvm_input_windows::ClipboardContent::Text)
    }
    /// Put text, a picture or a file list on the clipboard.
    fn clipboard_write_content(&self, content: flowkvm_input_windows::ClipboardContent) {
        if let flowkvm_input_windows::ClipboardContent::Text(t) = content {
            self.clipboard_write(t);
        }
    }
    fn process_sample(&self) -> ProcessSample;
    fn input_devices(&self) -> Vec<flowkvm_input_windows::InputDeviceInfo>;
    fn hook_stats(&self) -> Option<flowkvm_input_windows::HookStats>;
    /// Start the input hooks with a router; returns the sink to command it.
    fn start_hooks(
        &self,
        router: crate::router::Router<PlatformRouterIo>,
    ) -> Result<Arc<dyn RouterSink>, String>;
    fn stop_hooks(&self);
    fn input_sink(&self) -> Box<dyn InputSink>;
    /// Register the system-event callback (display, power, session, clipboard).
    fn start_system_events(&self, cb: SysEventCallback) -> Result<(), String>;
    /// Opt the process out of OS power throttling (EcoQoS). Returns whether it applied.
    fn disable_power_throttling(&self) -> bool {
        false
    }
    /// Put connected Wi-Fi adapters into low-latency (media streaming) mode while the returned
    /// guard lives. `None` if there is no connected Wi-Fi adapter.
    fn wifi_low_latency(&self) -> Option<LowLatencyGuard> {
        None
    }
    /// What this PC can do right now ([`flowkvm_protocol::caps`] bits) and, if something is
    /// missing, why (shown on the other PC). Permissions can change at runtime.
    fn capabilities(&self) -> (u32, String) {
        use flowkvm_protocol::caps::*;
        (
            CAPTURE | INJECT | CLIPBOARD_TEXT | CLIPBOARD_RICH | LOCK_SYNC,
            String::new(),
        )
    }
}

/// Keeps a platform low-latency setting active until dropped.
pub struct LowLatencyGuard {
    pub adapters: Vec<String>,
    pub _inner: Box<dyn Send + Sync>,
}

/// Cursor control used by the router.
pub struct PlatformRouterIo;

impl crate::router::RouterIo for PlatformRouterIo {
    fn set_cursor(&mut self, x: i32, y: i32) {
        #[cfg(windows)]
        flowkvm_input_windows::set_cursor_pos(x, y);
        #[cfg(not(windows))]
        let _ = (x, y);
    }
    fn lock_state(&self) -> Option<u8> {
        #[cfg(windows)]
        return Some(flowkvm_input_windows::lock_state());
        #[cfg(not(windows))]
        None
    }
}

#[cfg(windows)]
pub use win::WindowsPlatform;

#[cfg(windows)]
mod win {
    use super::*;
    use crate::router::Router;
    use flowkvm_input_windows as w;
    use parking_lot::Mutex;

    struct HookAdapter {
        router: Router<PlatformRouterIo>,
        rx: crossbeam_channel::Receiver<RouterCommand>,
    }

    impl HookAdapter {
        fn drain(&mut self) {
            while let Ok(c) = self.rx.try_recv() {
                self.router.handle(c);
            }
        }
    }

    impl w::HookHandler for HookAdapter {
        fn on_mouse(&mut self, ev: w::RawMouse) -> bool {
            self.router.on_mouse(ev)
        }
        fn on_key(&mut self, ev: w::RawKey) -> bool {
            self.router.on_win_key(ev)
        }
        fn on_wake(&mut self) {
            self.drain();
        }
        fn on_tick(&mut self) {
            self.drain();
            self.router.on_tick();
        }
    }

    struct WinRouterSink {
        tx: crossbeam_channel::Sender<RouterCommand>,
        waker: w::HookWaker,
    }

    impl RouterSink for WinRouterSink {
        fn send(&self, cmd: RouterCommand) {
            if self.tx.send(cmd).is_ok() {
                self.waker.wake();
            }
        }
    }

    struct WinSink(w::Injector);

    impl InputSink for WinSink {
        fn inject(&mut self, ev: &[flowkvm_protocol::InputEvent]) -> usize {
            self.0.inject(ev)
        }
        fn refresh_desktop(&mut self) {
            self.0.refresh_desktop();
        }
        fn sync_locks(&mut self, want: u8) {
            self.0.sync_locks(want);
        }
    }

    #[derive(Default)]
    pub struct WindowsPlatform {
        hooks: Mutex<Option<w::HookThread>>,
        sys: Mutex<Option<w::SysEventsThread>>,
    }

    impl WindowsPlatform {
        pub fn new() -> Self {
            w::enable_per_monitor_dpi();
            Self::default()
        }
    }

    impl Platform for WindowsPlatform {
        fn monitors(&self) -> Vec<MonitorInfo> {
            w::enumerate_monitors()
        }
        fn machine_info(&self) -> MachineInfo {
            w::machine_info()
        }
        fn clipboard_read(&self, max_bytes: usize) -> Option<String> {
            w::read_clipboard_text(max_bytes).ok().flatten()
        }
        fn clipboard_write(&self, text: String) {
            if let Some(s) = self.sys.lock().as_ref() {
                s.set_clipboard_text(text);
            }
        }
        fn clipboard_read_content(&self, limits: w::ClipLimits) -> Option<w::ClipboardContent> {
            w::read_clipboard(limits).ok().flatten()
        }
        fn clipboard_write_content(&self, content: w::ClipboardContent) {
            if let Some(s) = self.sys.lock().as_ref() {
                s.set_clipboard(content);
            }
        }
        fn process_sample(&self) -> ProcessSample {
            w::process_sample()
        }
        fn input_devices(&self) -> Vec<w::InputDeviceInfo> {
            w::input_devices()
        }
        fn hook_stats(&self) -> Option<w::HookStats> {
            self.hooks.lock().as_ref().map(|h| h.stats.snapshot())
        }
        fn start_hooks(
            &self,
            router: Router<PlatformRouterIo>,
        ) -> Result<Arc<dyn RouterSink>, String> {
            self.stop_hooks();
            let (tx, rx) = crossbeam_channel::unbounded();
            // Router contains a tokio Sender etc. and is Send; move it into the hook thread.
            let cell = Mutex::new(Some(router));
            let hook = w::HookThread::spawn(move || {
                let router = cell.lock().take().expect("router");
                Box::new(HookAdapter { router, rx })
            })
            .map_err(|e| e.to_string())?;
            let sink = Arc::new(WinRouterSink {
                tx,
                waker: hook.waker(),
            });
            *self.hooks.lock() = Some(hook);
            Ok(sink)
        }
        fn stop_hooks(&self) {
            if let Some(mut h) = self.hooks.lock().take() {
                h.stop();
            }
        }
        fn input_sink(&self) -> Box<dyn InputSink> {
            Box::new(WinSink(w::Injector::new()))
        }
        fn disable_power_throttling(&self) -> bool {
            w::disable_power_throttling()
        }
        fn wifi_low_latency(&self) -> Option<LowLatencyGuard> {
            let g = w::WifiLowLatency::enable()?;
            Some(LowLatencyGuard {
                adapters: g.adapters(),
                _inner: Box::new(g),
            })
        }
        fn start_system_events(&self, cb: SysEventCallback) -> Result<(), String> {
            let t = w::SysEventsThread::spawn(Box::new(cb)).map_err(|e| e.to_string())?;
            *self.sys.lock() = Some(t);
            Ok(())
        }
    }
}

/// Router access for the UI counters.
pub type SharedRouter = Arc<RouterShared>;

/// Headless platform for tests: fixed monitors, in-memory clipboard, no hooks.
pub struct FakePlatform {
    pub monitors: parking_lot::Mutex<Vec<MonitorInfo>>,
    pub clipboard: parking_lot::Mutex<Option<String>>,
    /// Pictures and file lists (text stays in `clipboard`).
    pub rich: parking_lot::Mutex<Option<flowkvm_input_windows::ClipboardContent>>,
}

impl FakePlatform {
    pub fn new(monitors: Vec<MonitorInfo>) -> Self {
        Self {
            monitors: parking_lot::Mutex::new(monitors),
            clipboard: parking_lot::Mutex::new(None),
            rich: parking_lot::Mutex::new(None),
        }
    }
}

struct NullSink;
impl InputSink for NullSink {
    fn inject(&mut self, ev: &[flowkvm_protocol::InputEvent]) -> usize {
        ev.len()
    }
}

struct NullRouterSink;
impl RouterSink for NullRouterSink {
    fn send(&self, _cmd: RouterCommand) {}
}

impl Platform for FakePlatform {
    fn monitors(&self) -> Vec<MonitorInfo> {
        self.monitors.lock().clone()
    }
    fn machine_info(&self) -> MachineInfo {
        MachineInfo {
            name: "TEST".into(),
            os: "test".into(),
            elevated: false,
            portable: false,
        }
    }
    fn clipboard_read(&self, _max: usize) -> Option<String> {
        self.clipboard.lock().clone()
    }
    fn clipboard_write(&self, text: String) {
        *self.clipboard.lock() = Some(text);
    }
    fn clipboard_read_content(
        &self,
        limits: flowkvm_input_windows::ClipLimits,
    ) -> Option<flowkvm_input_windows::ClipboardContent> {
        self.rich.lock().clone().or_else(|| {
            self.clipboard_read(limits.max_text_bytes)
                .map(flowkvm_input_windows::ClipboardContent::Text)
        })
    }
    fn clipboard_write_content(&self, content: flowkvm_input_windows::ClipboardContent) {
        match content {
            flowkvm_input_windows::ClipboardContent::Text(t) => self.clipboard_write(t),
            other => *self.rich.lock() = Some(other),
        }
    }
    fn process_sample(&self) -> ProcessSample {
        ProcessSample::default()
    }
    fn input_devices(&self) -> Vec<flowkvm_input_windows::InputDeviceInfo> {
        Vec::new()
    }
    fn hook_stats(&self) -> Option<flowkvm_input_windows::HookStats> {
        None
    }
    fn start_hooks(
        &self,
        _router: crate::router::Router<PlatformRouterIo>,
    ) -> Result<Arc<dyn RouterSink>, String> {
        Ok(Arc::new(NullRouterSink))
    }
    fn stop_hooks(&self) {}
    fn input_sink(&self) -> Box<dyn InputSink> {
        Box::new(NullSink)
    }
    fn start_system_events(&self, _cb: SysEventCallback) -> Result<(), String> {
        Ok(())
    }
}
