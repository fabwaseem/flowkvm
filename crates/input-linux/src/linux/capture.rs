//! Capture thread.
//!
//! On X11 it captures input like this:
//! * **At home** it watches XInput2 *raw* events on the root window. They are passive (every app
//!   still gets its input) and report motion even when the pointer is pinned at a screen edge,
//!   which is how the router notices the user pushing past it.
//! * **While another PC has control** (the handler reports [`HookHandler::is_remote`]) it grabs
//!   the pointer and keyboard, hides the cursor and keeps it parked: grabbed events reach only
//!   FlowKVM, which is how they are "swallowed". The grab is released the moment control comes
//!   back, and on every exit path.
//!
//! Under Wayland it captures through the InputCapture portal and libei (see `wayland.rs`).
//! Without either it only runs the router's housekeeping.
//!
//! The loop waits with `poll` on the X connection and a wake pipe, with a 100 ms tick.

use super::x11::X11;
use super::{session, Session};
use crate::{HookHandler, HookStats, LinuxError, LinuxResult, RawMouse};
use flowkvm_protocol::keys::evdev;
use flowkvm_protocol::{MouseButton, WheelAxis};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xinput::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{ConnectionExt as _, EventMask, GrabMode, GrabStatus};
use x11rb::protocol::Event;

#[derive(Default)]
pub struct SharedHookStats {
    pub mouse_events: AtomicU64,
    pub key_events: AtomicU64,
    pub injected_ignored: AtomicU64,
    pub reinstalls: AtomicU64,
    pub handler_panics: AtomicU64,
    pub max_callback_us: AtomicU64,
    /// Input capture is active.
    pub capturing: AtomicBool,
}

impl SharedHookStats {
    pub fn snapshot(&self) -> HookStats {
        HookStats {
            mouse_events: self.mouse_events.load(Relaxed),
            key_events: self.key_events.load(Relaxed),
            injected_ignored: self.injected_ignored.load(Relaxed),
            reinstalls: self.reinstalls.load(Relaxed),
            handler_panics: self.handler_panics.load(Relaxed),
            max_callback_us: self.max_callback_us.load(Relaxed),
        }
    }
}

/// Self-pipe used to wake the loop.
pub(crate) struct WakePipe {
    read: OwnedFd,
    write: OwnedFd,
    pub(crate) stop: AtomicBool,
}

impl WakePipe {
    fn new() -> std::io::Result<Self> {
        let mut fds = [0; 2];
        // SAFETY: pipe2 fills two fds we then own.
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_NONBLOCK | libc::O_CLOEXEC) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: fresh, owned descriptors.
        Ok(unsafe {
            Self {
                read: OwnedFd::from_raw_fd(fds[0]),
                write: OwnedFd::from_raw_fd(fds[1]),
                stop: AtomicBool::new(false),
            }
        })
    }
    fn signal(&self) {
        // SAFETY: writing one byte to our own pipe; a full pipe already means "woken".
        unsafe {
            libc::write(self.write.as_raw_fd(), [1u8].as_ptr().cast(), 1);
        }
    }
    fn drain(&self) {
        let mut buf = [0u8; 64];
        // SAFETY: non-blocking reads into a local buffer.
        while unsafe { libc::read(self.read.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) } > 0 {
        }
    }
}

/// Wakes the capture thread so its handler can process queued commands.
#[derive(Clone)]
pub struct HookWaker {
    pipe: Arc<WakePipe>,
}

impl HookWaker {
    pub fn wake(&self) {
        self.pipe.signal();
    }
}

pub struct HookThread {
    pipe: Arc<WakePipe>,
    join: Option<std::thread::JoinHandle<()>>,
    pub stats: Arc<SharedHookStats>,
}

impl HookThread {
    pub fn spawn<F>(make_handler: F) -> LinuxResult<Self>
    where
        F: FnOnce() -> Box<dyn HookHandler> + Send + 'static,
    {
        let stats = Arc::new(SharedHookStats::default());
        let pipe = Arc::new(WakePipe::new().map_err(|e| LinuxError::Failed(e.to_string()))?);
        let (p, st) = (pipe.clone(), stats.clone());
        let join = std::thread::Builder::new()
            .name("flowkvm-hook".into())
            .spawn(move || {
                let handler = make_handler();
                let x11 = (session() == Session::X11)
                    .then(X11::connect)
                    .flatten()
                    .and_then(Capture::new);
                match x11 {
                    Some(c) => {
                        st.capturing.store(true, Relaxed);
                        c.run(handler, &p, &st);
                        st.capturing.store(false, Relaxed);
                    }
                    None if session() == Session::Wayland => {
                        if let Some(handler) = super::wayland::run(handler, &p, &st) {
                            tick_only(handler, &p, &st);
                        }
                    }
                    None => tick_only(handler, &p, &st),
                }
            })
            .map_err(|_| LinuxError::ThreadStart)?;
        Ok(Self {
            pipe,
            join: Some(join),
            stats,
        })
    }

    pub fn waker(&self) -> HookWaker {
        HookWaker {
            pipe: self.pipe.clone(),
        }
    }

    /// True if input capture is active.
    pub fn capturing(&self) -> bool {
        self.stats.capturing.load(Relaxed)
    }

    pub fn stop(&mut self) {
        if let Some(j) = self.join.take() {
            self.pipe.stop.store(true, Relaxed);
            self.pipe.signal();
            let _ = j.join();
        }
    }
}

impl Drop for HookThread {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Wait until the pipe (or `fd`) is readable or 100 ms passed. Returns (woken, fd readable).
fn wait(pipe: &WakePipe, fd: Option<i32>, timeout: Duration) -> (bool, bool) {
    let mut fds = vec![libc::pollfd {
        fd: pipe.read.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    }];
    if let Some(fd) = fd {
        fds.push(libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        });
    }
    // SAFETY: fds is a valid array for its length.
    unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, timeout.as_millis() as i32) };
    let woken = fds[0].revents != 0;
    if woken {
        pipe.drain();
    }
    (woken, fds.get(1).is_some_and(|f| f.revents != 0))
}

fn guarded(stats: &SharedHookStats, f: impl FnOnce()) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err() {
        stats.handler_panics.fetch_add(1, Relaxed);
    }
}

fn tick_only(mut handler: Box<dyn HookHandler>, pipe: &WakePipe, stats: &SharedHookStats) {
    let mut last_tick = Instant::now();
    while !pipe.stop.load(Relaxed) {
        let (woken, _) = wait(pipe, None, Duration::from_millis(100));
        guarded(stats, || {
            if woken {
                handler.on_wake();
            }
            if last_tick.elapsed() >= Duration::from_millis(100) {
                last_tick = Instant::now();
                handler.on_tick();
            }
        });
    }
}

struct Capture {
    x: X11,
    grabbed: bool,
    /// Where the pointer is parked while grabbed (the router's last `set_cursor`).
    park: (i16, i16),
    screen: (i16, i16),
}

impl Capture {
    fn new(x: X11) -> Option<Self> {
        // XInput 2.2 for raw events on the root window.
        x.conn.xinput_xi_query_version(2, 2).ok()?.reply().ok()?;
        x.conn.xfixes_query_version(4, 0).ok()?.reply().ok()?;
        let mask = xinput::XIEventMask::RAW_MOTION
            | xinput::XIEventMask::RAW_BUTTON_PRESS
            | xinput::XIEventMask::RAW_BUTTON_RELEASE
            | xinput::XIEventMask::RAW_KEY_PRESS
            | xinput::XIEventMask::RAW_KEY_RELEASE;
        x.conn
            .xinput_xi_select_events(
                x.root,
                &[xinput::EventMask {
                    deviceid: xinput::Device::ALL_MASTER.into(),
                    mask: vec![mask],
                }],
            )
            .ok()?
            .check()
            .ok()?;
        let geo = x.conn.get_geometry(x.root).ok()?.reply().ok()?;
        Some(Self {
            park: ((geo.width / 2) as i16, (geo.height / 2) as i16),
            screen: (geo.width as i16, geo.height as i16),
            x,
            grabbed: false,
        })
    }

    fn pointer(&self) -> Option<(i32, i32)> {
        let p = self.x.conn.query_pointer(self.x.root).ok()?.reply().ok()?;
        Some((p.root_x as i32, p.root_y as i32))
    }

    fn grab(&mut self) -> bool {
        // Park where the router put the cursor (its set_cursor already warped it).
        if let Some((x, y)) = self.pointer() {
            self.park = (x as i16, y as i16);
        }
        let mask = EventMask::POINTER_MOTION | EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE;
        // Another app may hold a grab briefly (menus): retry for up to a second.
        for _ in 0..20 {
            let p = self
                .x
                .conn
                .grab_pointer(
                    false,
                    self.x.root,
                    mask,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                    x11rb::NONE,
                    x11rb::NONE,
                    x11rb::CURRENT_TIME,
                )
                .ok()
                .and_then(|c| c.reply().ok());
            let k = self
                .x
                .conn
                .grab_keyboard(
                    false,
                    self.x.root,
                    x11rb::CURRENT_TIME,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                )
                .ok()
                .and_then(|c| c.reply().ok());
            let ok = p.is_some_and(|r| r.status == GrabStatus::SUCCESS)
                && k.is_some_and(|r| r.status == GrabStatus::SUCCESS);
            if ok {
                let _ = self.x.conn.xfixes_hide_cursor(self.x.root);
                self.x.flush();
                self.grabbed = true;
                return true;
            }
            self.ungrab();
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    fn ungrab(&mut self) {
        let _ = self.x.conn.ungrab_pointer(x11rb::CURRENT_TIME);
        let _ = self.x.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
        if self.grabbed {
            let _ = self.x.conn.xfixes_show_cursor(self.x.root);
        }
        self.x.flush();
        self.grabbed = false;
    }

    fn warp_to_park(&self) {
        let _ = self.x.conn.warp_pointer(
            x11rb::NONE,
            self.x.root,
            0,
            0,
            0,
            0,
            self.park.0,
            self.park.1,
        );
        self.x.flush();
    }

    /// Grab or release to match the router's state.
    fn sync(&mut self, handler: &dyn HookHandler, stats: &SharedHookStats) {
        let remote = handler.is_remote();
        if remote && !self.grabbed {
            if !self.grab() {
                stats.reinstalls.fetch_add(1, Relaxed);
            }
        } else if !remote && self.grabbed {
            self.ungrab();
        }
    }

    fn run(mut self, mut handler: Box<dyn HookHandler>, pipe: &WakePipe, stats: &SharedHookStats) {
        let fd = self.x.conn.stream().as_raw_fd();
        let mut last_tick = Instant::now();
        while !pipe.stop.load(Relaxed) {
            // Handle everything already queued before sleeping.
            while let Ok(Some(ev)) = self.x.conn.poll_for_event() {
                let started = Instant::now();
                guarded(stats, || self.on_event(ev, handler.as_mut(), stats));
                stats
                    .max_callback_us
                    .fetch_max(started.elapsed().as_micros() as u64, Relaxed);
                self.sync(handler.as_ref(), stats);
            }
            let (woken, _) = wait(pipe, Some(fd), Duration::from_millis(100));
            guarded(stats, || {
                if woken {
                    handler.on_wake();
                }
                if last_tick.elapsed() >= Duration::from_millis(100) {
                    last_tick = Instant::now();
                    handler.on_tick();
                }
            });
            self.sync(handler.as_ref(), stats);
            if self.x.conn.flush().is_err() {
                break; // X server gone
            }
        }
        self.ungrab();
    }

    fn on_event(&mut self, ev: Event, handler: &mut dyn HookHandler, stats: &SharedHookStats) {
        match ev {
            // ----- at home: passive raw events --------------------------------------------
            Event::XinputRawMotion(e) if !self.grabbed => {
                stats.mouse_events.fetch_add(1, Relaxed);
                let Some((mut x, mut y)) = self.pointer() else {
                    return;
                };
                // At a screen edge the pointer can't move further; the raw delta still says
                // which way the user pushed, so report a position just past the edge.
                let (dx, dy) = raw_delta(&e);
                if x <= 0 && dx < 0.0 {
                    x = -1;
                } else if x >= self.screen.0 as i32 - 1 && dx > 0.0 {
                    x = self.screen.0 as i32;
                }
                if y <= 0 && dy < 0.0 {
                    y = -1;
                } else if y >= self.screen.1 as i32 - 1 && dy > 0.0 {
                    y = self.screen.1 as i32;
                }
                handler.on_mouse(RawMouse::Move { x, y });
            }
            Event::XinputRawKeyPress(e) if !self.grabbed => {
                stats.key_events.fetch_add(1, Relaxed);
                handler.on_hid_key(raw_key(e.detail), false);
            }
            Event::XinputRawKeyRelease(e) if !self.grabbed => {
                stats.key_events.fetch_add(1, Relaxed);
                handler.on_hid_key(raw_key(e.detail), true);
            }
            Event::XinputRawButtonPress(e) if !self.grabbed => {
                stats.mouse_events.fetch_add(1, Relaxed);
                if let Some((x, y)) = self.pointer() {
                    button_event(handler, e.detail, true, x, y);
                }
            }
            Event::XinputRawButtonRelease(e) if !self.grabbed => {
                stats.mouse_events.fetch_add(1, Relaxed);
                if let Some((x, y)) = self.pointer() {
                    button_event(handler, e.detail, false, x, y);
                }
            }
            // ----- while grabbed: core events reach only us -------------------------------
            Event::MotionNotify(e) if self.grabbed => {
                stats.mouse_events.fetch_add(1, Relaxed);
                let (x, y) = (e.root_x as i32, e.root_y as i32);
                if (x, y) == (self.park.0 as i32, self.park.1 as i32) {
                    return; // our own warp
                }
                handler.on_mouse(RawMouse::Move { x, y });
                self.warp_to_park();
            }
            Event::ButtonPress(e) if self.grabbed => {
                stats.mouse_events.fetch_add(1, Relaxed);
                button_event(
                    handler,
                    e.detail as u32,
                    true,
                    e.root_x as i32,
                    e.root_y as i32,
                );
            }
            Event::ButtonRelease(e) if self.grabbed => {
                stats.mouse_events.fetch_add(1, Relaxed);
                button_event(
                    handler,
                    e.detail as u32,
                    false,
                    e.root_x as i32,
                    e.root_y as i32,
                );
            }
            Event::KeyPress(e) if self.grabbed => {
                stats.key_events.fetch_add(1, Relaxed);
                handler.on_hid_key(raw_key(e.detail as u32), false);
            }
            Event::KeyRelease(e) if self.grabbed => {
                stats.key_events.fetch_add(1, Relaxed);
                handler.on_hid_key(raw_key(e.detail as u32), true);
            }
            _ => {}
        }
    }
}

/// HID code for an X key code (evdev + 8).
fn raw_key(detail: u32) -> Option<flowkvm_protocol::KeyCode> {
    (detail as u16).checked_sub(8).and_then(evdev::to_hid)
}

fn raw_delta(e: &xinput::RawMotionEvent) -> (f64, f64) {
    // Valuators 0 and 1 are X and Y when present (the mask says which ones follow).
    let mask = e.valuator_mask.first().copied().unwrap_or(0);
    let mut vals = e.axisvalues_raw.iter();
    let mut take = |bit: u32| -> f64 {
        if mask & (1 << bit) != 0 {
            vals.next().map_or(0.0, fp3232)
        } else {
            0.0
        }
    };
    let dx = take(0);
    let dy = take(1);
    (dx, dy)
}

fn fp3232(v: &xinput::Fp3232) -> f64 {
    v.integral as f64 + v.frac as f64 / 4_294_967_296.0
}

/// X button numbers: 1 left, 2 middle, 3 right, 4/5 wheel up/down, 6/7 wheel left/right,
/// 8/9 back/forward.
fn button_event(handler: &mut dyn HookHandler, detail: u32, down: bool, x: i32, y: i32) {
    let button = match detail {
        1 => MouseButton::Left,
        2 => MouseButton::Middle,
        3 => MouseButton::Right,
        8 => MouseButton::X1,
        9 => MouseButton::X2,
        4..=7 => {
            if down {
                let (axis, delta) = match detail {
                    4 => (WheelAxis::Vertical, 120),
                    5 => (WheelAxis::Vertical, -120),
                    6 => (WheelAxis::Horizontal, -120),
                    _ => (WheelAxis::Horizontal, 120),
                };
                handler.on_mouse(RawMouse::Wheel { axis, delta, x, y });
            }
            return;
        }
        _ => return,
    };
    handler.on_mouse(RawMouse::Button { button, down, x, y });
}
