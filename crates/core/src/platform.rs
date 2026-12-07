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

/// Receives captured sound: (sample rate, channels, interleaved samples).
pub type AudioSink = Box<dyn FnMut(u32, u16, &[i16]) + Send>;

pub type SysEventCallback = Box<dyn Fn(SysEvent) + Send + Sync>;

/// Receives camera frames: (width, height, JPEG).
pub type CamSink = Box<dyn FnMut(u16, u16, Vec<u8>) + Send>;

/// See [`Platform::watch_notifications`]: (app, title, body).
pub type NotificationCallback = Box<dyn Fn(String, String, String) + Send + Sync>;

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
    /// Put files on the clipboard whose data is read from `source` only when pasted. Returns
    /// false where the platform can't (the caller then fetches the files right away).
    fn clipboard_set_virtual(
        &self,
        _entries: Vec<flowkvm_input_windows::VirtualEntry>,
        _source: Arc<dyn flowkvm_input_windows::VirtualSource>,
    ) -> bool {
        false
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
    /// A full-screen app (game, video, presentation) is in front on this PC.
    fn foreground_is_fullscreen(&self) -> bool {
        false
    }
    /// Sleep, restart or shut down this PC.
    fn power(&self, _action: flowkvm_protocol::PowerAction) -> bool {
        false
    }
    /// The app in front on this PC, as [`flowkvm_input_windows::app_name`] names it.
    fn foreground_app(&self) -> Option<String> {
        None
    }
    /// Battery, Wi-Fi signal and network adapters of this PC (shown on the other PCs).
    fn device_status(&self) -> flowkvm_protocol::DeviceStatus {
        flowkvm_protocol::DeviceStatus::default()
    }
    /// Lock the screen. Returns whether it worked.
    fn lock_screen(&self) -> bool {
        false
    }
    /// Turn the display on if it went to sleep (the pointer just arrived here).
    fn wake_display(&self) {}
    /// Call `cb(app, title, body)` for each notification shown on this PC, from now on.
    /// Returns whether this PC can (Linux; Windows only lets packaged apps read them, and
    /// macOS doesn't at all).
    fn watch_notifications(&self, _cb: NotificationCallback) -> bool {
        false
    }
    /// The pixels of a rectangle of this PC's desktop (in the units of [`Platform::monitors`]),
    /// as BGRA rows from the top. `None` where it can't be read.
    fn capture_rect(&self, _x: i32, _y: i32, _w: u32, _h: u32) -> Option<Vec<u8>> {
        None
    }
    /// The screensaver is running or the screen turned itself off.
    fn screen_resting(&self) -> bool {
        false
    }
    /// Turn the screen off now (another PC did). Returns whether it worked.
    fn screen_off(&self) -> bool {
        false
    }
    /// How this PC captures and injects input (shown in Diagnostics).
    fn backend(&self) -> String {
        "test".into()
    }
    /// Milliseconds since the last keyboard or mouse input on this PC (including input
    /// FlowKVM injected); `None` where it can't be read.
    fn idle_ms(&self) -> Option<u64> {
        None
    }
    /// Name of the connected Wi-Fi network, if any.
    fn wifi_name(&self) -> Option<String> {
        None
    }
    /// Game controllers connected to this PC.
    fn read_gamepads(&self) -> Vec<flowkvm_protocol::GamepadState> {
        Vec::new()
    }
    /// Play a game controller state on a virtual controller.
    fn play_gamepad(&self, _s: flowkvm_protocol::GamepadState) {}
    /// Unplug the virtual controllers.
    fn reset_gamepads(&self) {}
    /// Virtual controllers can be made here.
    fn gamepads_available(&self) -> bool {
        false
    }
    /// Set up what playing controllers needs (a driver, or access to it). Blocking; may ask
    /// the user for permission.
    fn setup_gamepads(&self) -> Result<(), String> {
        Err("Not available on this system.".into())
    }
    /// Capture what this PC plays; `cb` gets (rate, channels, samples). Stops when the
    /// returned guard is dropped. `None` where it isn't possible.
    fn start_audio_capture(&self, _cb: AudioSink) -> Option<Box<dyn Send>> {
        None
    }
    /// Play sound from another PC.
    fn play_audio(&self, _rate: u32, _channels: u16, _pcm: Vec<i16>) {}
    /// Record this PC's microphone for another PC; dropping the result stops it.
    fn start_mic_capture(&self, _cb: AudioSink) -> Option<Box<dyn Send>> {
        None
    }
    /// Play another PC's microphone into this PC's virtual cable (where apps pick it up).
    fn play_mic(&self, _rate: u32, _channels: u16, _pcm: Vec<i16>) {}
    /// Capture this PC's camera for another PC (JPEG frames); dropping the result stops it.
    fn start_cam_capture(&self, _cb: CamSink) -> Option<Box<dyn Send>> {
        None
    }
    /// Show another PC's camera frame (JPEG) in this PC's virtual camera.
    fn show_cam_frame(&self, _jpeg: &[u8]) {}
    /// The virtual camera apps choose to use another PC's camera. `None` when none is
    /// installed.
    fn virtual_cam(&self) -> Option<String> {
        None
    }
    /// The virtual cable to play a shared microphone into: (its playback device, the
    /// microphone apps choose). `None` when none is installed.
    fn virtual_mic(&self) -> Option<(String, String)> {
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
        #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
        backend::set_cursor_pos(x, y);
        #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
        let _ = (x, y);
    }
    fn lock_state(&self) -> Option<u8> {
        #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
        return Some(backend::lock_state());
        #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
        None
    }
}

#[cfg(target_os = "linux")]
pub use flowkvm_input_linux as backend;
#[cfg(target_os = "macos")]
pub use flowkvm_input_macos as backend;
/// The OS backend: the same set of functions on every supported system.
#[cfg(windows)]
pub use flowkvm_input_windows as backend;

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
pub use native::NativePlatform;
/// Kept for existing callers.
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
pub type WindowsPlatform = NativePlatform;

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
mod native {
    use super::backend as w;
    use super::*;
    use crate::router::Router;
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
        fn on_hid_key(&mut self, code: Option<flowkvm_protocol::KeyCode>, up: bool) -> bool {
            match code {
                Some(c) => self.router.on_key(c, up),
                None => self.router.on_unmapped_key(),
            }
        }
        fn is_remote(&self) -> bool {
            self.router.owner() != flowkvm_state::LOCAL_OWNER
        }
        fn on_mouse_delta(&mut self, dx: i32, dy: i32) -> bool {
            self.router.on_mouse_delta(dx, dy)
        }
        fn on_capture_lost(&mut self) {
            self.router
                .force_local(crate::router::SwitchReason::Requested);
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

    struct WinSink(w::Injector, #[cfg(windows)] w::secure::SecureLink);

    impl InputSink for WinSink {
        fn inject(&mut self, ev: &[flowkvm_protocol::InputEvent]) -> usize {
            // A UAC prompt or the sign-in screen: only the SYSTEM helper can reach it (when
            // "UAC prompts and the sign-in screen" is set up on this PC).
            #[cfg(windows)]
            if self.1.secure_now() && self.1.send(ev) {
                return ev.len();
            }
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
    pub struct NativePlatform {
        hooks: Mutex<Option<w::HookThread>>,
        sys: Mutex<Option<w::SysEventsThread>>,
        pads: Mutex<Option<w::VirtualPads>>,
        player: Mutex<Option<w::AudioPlayer>>,
        #[cfg(any(windows, target_os = "macos"))]
        mic_player: Mutex<Option<crate::mic::MicPlayer>>,
        #[cfg(windows)]
        vcam: Mutex<Option<w::ObsVirtualCam>>,
        /// When opening the sound output last failed (not retried for a while).
        player_failed: Mutex<Option<std::time::Instant>>,
    }

    impl NativePlatform {
        pub fn new() -> Self {
            w::enable_per_monitor_dpi();
            Self::default()
        }
    }

    impl Platform for NativePlatform {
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
        #[cfg(windows)]
        fn clipboard_set_virtual(
            &self,
            entries: Vec<w::VirtualEntry>,
            source: Arc<dyn w::VirtualSource>,
        ) -> bool {
            match w::set_virtual_files(entries, source) {
                Ok(()) => true,
                Err(e) => {
                    tracing::warn!(error = %e, "virtual files unavailable; fetching now");
                    false
                }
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
            Box::new(WinSink(
                w::Injector::new(),
                #[cfg(windows)]
                Default::default(),
            ))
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
        fn foreground_is_fullscreen(&self) -> bool {
            w::foreground_is_fullscreen()
        }
        fn foreground_app(&self) -> Option<String> {
            w::foreground_app()
        }
        fn power(&self, action: flowkvm_protocol::PowerAction) -> bool {
            w::power_action(action as u8)
        }
        fn device_status(&self) -> flowkvm_protocol::DeviceStatus {
            let p = w::power_status();
            flowkvm_protocol::DeviceStatus {
                battery: p.map(|p| p.percent),
                charging: p.is_some_and(|p| p.charging),
                wifi: w::wifi_signal(),
                macs: w::mac_addresses(),
                idle_s: w::idle_ms().map(|ms| (ms / 1000).min(60_000) as u16),
            }
        }
        fn lock_screen(&self) -> bool {
            w::lock_screen()
        }
        fn wake_display(&self) {
            w::wake_display();
        }
        fn screen_resting(&self) -> bool {
            w::screen_resting()
        }
        #[cfg(any(windows, target_os = "linux"))]
        fn capture_rect(&self, x: i32, y: i32, wd: u32, h: u32) -> Option<Vec<u8>> {
            w::capture_rect(x, y, wd, h)
        }
        #[cfg(target_os = "linux")]
        fn watch_notifications(&self, cb: NotificationCallback) -> bool {
            w::shell::watch_notifications(cb)
        }
        fn screen_off(&self) -> bool {
            w::screen_off()
        }
        fn backend(&self) -> String {
            w::backend_name()
        }
        fn idle_ms(&self) -> Option<u64> {
            w::idle_ms()
        }
        fn wifi_name(&self) -> Option<String> {
            w::wifi_name()
        }
        fn read_gamepads(&self) -> Vec<flowkvm_protocol::GamepadState> {
            w::read_gamepads()
        }
        fn play_gamepad(&self, s: flowkvm_protocol::GamepadState) {
            self.pads
                .lock()
                .get_or_insert_with(w::VirtualPads::new)
                .update(s);
        }
        fn reset_gamepads(&self) {
            if let Some(p) = self.pads.lock().as_ref() {
                p.reset();
            }
        }
        fn gamepads_available(&self) -> bool {
            w::virtual_pads_available()
        }
        fn setup_gamepads(&self) -> Result<(), String> {
            w::install_virtual_pad_driver()
        }
        fn start_audio_capture(&self, cb: AudioSink) -> Option<Box<dyn Send>> {
            w::start_audio_capture(cb).map(|g| Box::new(g) as Box<dyn Send>)
        }
        #[cfg(any(windows, target_os = "macos"))]
        fn start_mic_capture(&self, cb: AudioSink) -> Option<Box<dyn Send>> {
            crate::mic::start_capture(cb).map(|c| Box::new(c) as Box<dyn Send>)
        }
        #[cfg(any(windows, target_os = "macos"))]
        fn play_mic(&self, rate: u32, channels: u16, pcm: Vec<i16>) {
            let mut p = self.mic_player.lock();
            if p.is_none() {
                *p = crate::mic::MicPlayer::new();
            }
            if let Some(p) = p.as_ref() {
                p.play(rate, channels, pcm);
            }
        }
        #[cfg(any(windows, target_os = "macos"))]
        fn virtual_mic(&self) -> Option<(String, String)> {
            crate::mic::virtual_mic()
        }
        #[cfg(any(windows, target_os = "macos"))]
        fn start_cam_capture(&self, cb: CamSink) -> Option<Box<dyn Send>> {
            crate::cam::start_capture(cb).map(|c| Box::new(c) as Box<dyn Send>)
        }
        #[cfg(windows)]
        fn show_cam_frame(&self, jpeg: &[u8]) {
            use crate::cam::{FPS, HEIGHT, WIDTH};
            let mut v = self.vcam.lock();
            if v.is_none() {
                *v = w::ObsVirtualCam::new(WIDTH, HEIGHT, FPS);
                if v.is_none() {
                    return; // OBS's own virtual camera is on
                }
            }
            if let Some(cam) = v.as_mut() {
                let (w, h) = cam.size();
                if let Some(nv12) = crate::cam::jpeg_to_nv12(jpeg, w, h) {
                    let ts = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos() as u64 / 100)
                        .unwrap_or(0);
                    cam.write(&nv12, ts);
                }
            }
        }
        #[cfg(windows)]
        fn virtual_cam(&self) -> Option<String> {
            w::obs_virtual_camera_installed().then(|| "OBS Virtual Camera".to_string())
        }
        fn play_audio(&self, rate: u32, channels: u16, pcm: Vec<i16>) {
            let mut p = self.player.lock();
            if p.is_none() {
                let mut failed = self.player_failed.lock();
                if failed.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(10)) {
                    return;
                }
                *p = w::AudioPlayer::new();
                *failed = p.is_none().then(std::time::Instant::now);
            }
            if let Some(p) = p.as_ref() {
                p.play(rate, channels, pcm);
            }
        }
        fn start_system_events(&self, cb: SysEventCallback) -> Result<(), String> {
            let t = w::SysEventsThread::spawn(Box::new(cb)).map_err(|e| e.to_string())?;
            *self.sys.lock() = Some(t);
            Ok(())
        }
        #[cfg(target_os = "macos")]
        fn capabilities(&self) -> (u32, String) {
            use flowkvm_protocol::caps::*;
            let p = w::permissions();
            let capturing = self.hooks.lock().as_ref().is_some_and(|h| h.capturing());
            let mut caps = CLIPBOARD_TEXT | CLIPBOARD_RICH | LOCK_SYNC;
            let mut missing = Vec::new();
            if p.accessibility {
                caps |= INJECT;
            } else {
                missing.push("Accessibility");
            }
            if capturing || p.input_monitoring {
                caps |= CAPTURE;
            } else {
                missing.push("Input Monitoring");
            }
            let detail = if missing.is_empty() {
                String::new()
            } else {
                format!(
                    "On the Mac, turn on FlowKVM in System Settings → Privacy & Security → {}",
                    missing.join(" and ")
                )
            };
            (caps, detail)
        }
        #[cfg(target_os = "linux")]
        fn capabilities(&self) -> (u32, String) {
            use flowkvm_protocol::caps::*;
            let mut caps = CLIPBOARD_TEXT | CLIPBOARD_RICH | LOCK_SYNC;
            match w::injection_problem() {
                None => {
                    caps |= INJECT;
                    (caps, String::new())
                }
                Some(why) => (caps, why),
            }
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
    /// Accept files fetched on paste (like Windows); off: the engine fetches them at once.
    pub virtual_ok: std::sync::atomic::AtomicBool,
    /// Files put on the clipboard to be fetched on paste.
    pub virtual_files: parking_lot::Mutex<Option<VirtualClip>>,
    /// The router given to `start_hooks` (tests drive it as if keys were pressed here).
    pub hooked: Arc<parking_lot::Mutex<Option<crate::router::Router<PlatformRouterIo>>>>,
    /// Everything injected through `input_sink`.
    pub injected: Arc<parking_lot::Mutex<Vec<flowkvm_protocol::InputEvent>>>,
    /// Samples of another PC's microphone played here.
    pub mic_played: Arc<std::sync::atomic::AtomicUsize>,
    /// Frames of another PC's camera shown here.
    pub cam_shown: Arc<std::sync::atomic::AtomicUsize>,
}

/// Files on the fake clipboard that are read when "pasted".
pub type VirtualClip = (
    Vec<flowkvm_input_windows::VirtualEntry>,
    Arc<dyn flowkvm_input_windows::VirtualSource>,
);

impl FakePlatform {
    pub fn new(monitors: Vec<MonitorInfo>) -> Self {
        Self {
            monitors: parking_lot::Mutex::new(monitors),
            clipboard: parking_lot::Mutex::new(None),
            rich: parking_lot::Mutex::new(None),
            virtual_ok: std::sync::atomic::AtomicBool::new(false),
            virtual_files: parking_lot::Mutex::new(None),
            hooked: Default::default(),
            injected: Default::default(),
            mic_played: Default::default(),
            cam_shown: Default::default(),
        }
    }
}

struct RecordingSink(Arc<parking_lot::Mutex<Vec<flowkvm_protocol::InputEvent>>>);
impl InputSink for RecordingSink {
    fn inject(&mut self, ev: &[flowkvm_protocol::InputEvent]) -> usize {
        self.0.lock().extend_from_slice(ev);
        ev.len()
    }
}

/// Commands for the fake hooks go straight to the router they hold.
struct FakeRouterSink(Arc<parking_lot::Mutex<Option<crate::router::Router<PlatformRouterIo>>>>);
impl RouterSink for FakeRouterSink {
    fn send(&self, cmd: RouterCommand) {
        if let Some(r) = self.0.lock().as_mut() {
            r.handle(cmd);
        }
    }
}

/// A fake microphone: a quiet tone every 10 ms until dropped.
struct FakeMic(Arc<std::sync::atomic::AtomicBool>);
impl Drop for FakeMic {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

impl Platform for FakePlatform {
    fn monitors(&self) -> Vec<MonitorInfo> {
        self.monitors.lock().clone()
    }
    fn start_mic_capture(&self, mut cb: AudioSink) -> Option<Box<dyn Send>> {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let s = stop.clone();
        std::thread::spawn(move || {
            let tone: Vec<i16> = (0..480).map(|i| ((i % 48) * 100) as i16).collect();
            while !s.load(std::sync::atomic::Ordering::Relaxed) {
                cb(48_000, 1, &tone);
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        });
        Some(Box::new(FakeMic(stop)))
    }
    fn play_mic(&self, _rate: u32, _channels: u16, pcm: Vec<i16>) {
        self.mic_played
            .fetch_add(pcm.len(), std::sync::atomic::Ordering::Relaxed);
    }
    fn virtual_mic(&self) -> Option<(String, String)> {
        Some(("Fake cable input".into(), "Fake cable output".into()))
    }
    fn start_cam_capture(&self, mut cb: CamSink) -> Option<Box<dyn Send>> {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let s = stop.clone();
        std::thread::spawn(move || {
            while !s.load(std::sync::atomic::Ordering::Relaxed) {
                cb(640, 480, vec![0xFF, 0xD8, 0xFF, 0xD9]);
                std::thread::sleep(std::time::Duration::from_millis(33));
            }
        });
        Some(Box::new(FakeMic(stop)))
    }
    fn show_cam_frame(&self, _jpeg: &[u8]) {
        self.cam_shown
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    fn virtual_cam(&self) -> Option<String> {
        Some("Fake camera".into())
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
            flowkvm_input_windows::ClipboardContent::Html { text, .. } => {
                self.clipboard_write(text)
            }
            other => *self.rich.lock() = Some(other),
        }
    }
    fn clipboard_set_virtual(
        &self,
        entries: Vec<flowkvm_input_windows::VirtualEntry>,
        source: Arc<dyn flowkvm_input_windows::VirtualSource>,
    ) -> bool {
        if !self.virtual_ok.load(std::sync::atomic::Ordering::Relaxed) {
            return false;
        }
        *self.virtual_files.lock() = Some((entries, source));
        true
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
        router: crate::router::Router<PlatformRouterIo>,
    ) -> Result<Arc<dyn RouterSink>, String> {
        *self.hooked.lock() = Some(router);
        Ok(Arc::new(FakeRouterSink(self.hooked.clone())))
    }
    fn stop_hooks(&self) {
        *self.hooked.lock() = None;
    }
    fn input_sink(&self) -> Box<dyn InputSink> {
        Box::new(RecordingSink(self.injected.clone()))
    }
    fn start_system_events(&self, _cb: SysEventCallback) -> Result<(), String> {
        Ok(())
    }
}
