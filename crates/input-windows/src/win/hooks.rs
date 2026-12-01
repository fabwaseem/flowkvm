//! Low-level keyboard and mouse hooks on a dedicated message-pump thread.
//!
//! The hook procedures do the minimum: parse the event, skip injected input, call the
//! handler (which decides suppress/pass-through in O(monitors) without blocking), and return.

use crate::{api_err, HookHandler, HookStats, RawKey, RawMouse, WinError, WinResult};
use flowkvm_protocol::{MouseButton, WheelAxis};
use std::cell::RefCell;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Instant;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, KillTimer, PeekMessageW, PostThreadMessageW,
    SetTimer, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HC_ACTION, HHOOK,
    KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP,
    WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP,
    WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

const LLMHF_INJECTED: u32 = 0x1;
const LLMHF_LOWER_IL_INJECTED: u32 = 0x2;
const LLKHF_EXTENDED: u32 = 0x1;
const LLKHF_LOWER_IL_INJECTED: u32 = 0x2;
const LLKHF_INJECTED: u32 = 0x10;
const LLKHF_UP: u32 = 0x80;
const XBUTTON1: u16 = 1;

const WM_FLOWKVM_WAKE: u32 = WM_APP + 1;
const TICK_MS: u32 = 100;

/// Shared counters readable from any thread.
#[derive(Default)]
pub struct SharedHookStats {
    pub mouse_events: AtomicU64,
    pub key_events: AtomicU64,
    pub injected_ignored: AtomicU64,
    pub reinstalls: AtomicU64,
    pub handler_panics: AtomicU64,
    pub max_callback_us: AtomicU64,
    /// `GetTickCount` of the last event the hook saw.
    pub last_event_tick: AtomicU32,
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

struct ThreadState {
    handler: Box<dyn HookHandler>,
    stats: Arc<SharedHookStats>,
    broken: bool,
}

thread_local! {
    static STATE: RefCell<Option<ThreadState>> = const { RefCell::new(None) };
}

/// Wakes the hook thread so its handler can process queued commands.
#[derive(Clone, Copy, Debug)]
pub struct HookWaker {
    thread_id: u32,
}

impl HookWaker {
    pub fn wake(&self) {
        // SAFETY: posting to a thread id is always memory-safe; failure only means it exited.
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_FLOWKVM_WAKE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Running hook thread. Dropping it stops the thread and removes the hooks.
pub struct HookThread {
    thread_id: u32,
    join: Option<std::thread::JoinHandle<()>>,
    pub stats: Arc<SharedHookStats>,
}

impl HookThread {
    /// Start the hook thread. `make_handler` runs on the new thread.
    pub fn spawn<F>(make_handler: F) -> WinResult<Self>
    where
        F: FnOnce() -> Box<dyn HookHandler> + Send + 'static,
    {
        let stats = Arc::new(SharedHookStats::default());
        let (tx, rx) = std::sync::mpsc::channel::<WinResult<u32>>();
        let st = stats.clone();
        let join = std::thread::Builder::new()
            .name("flowkvm-hook".into())
            .spawn(move || hook_thread_main(make_handler, st, tx))
            .map_err(|_| WinError::ThreadStart)?;
        let thread_id = rx.recv().map_err(|_| WinError::ThreadStart)??;
        Ok(Self {
            thread_id,
            join: Some(join),
            stats,
        })
    }

    pub fn waker(&self) -> HookWaker {
        HookWaker {
            thread_id: self.thread_id,
        }
    }

    pub fn stop(&mut self) {
        if let Some(j) = self.join.take() {
            // SAFETY: see HookWaker::wake.
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            let _ = j.join();
        }
    }
}

impl Drop for HookThread {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Hooks {
    mouse: HHOOK,
    keyboard: HHOOK,
}

fn install() -> WinResult<Hooks> {
    // SAFETY: plain Win32 calls with valid function pointers living for the program lifetime.
    unsafe {
        let hmod = GetModuleHandleW(None).map_err(|e| api_err("GetModuleHandleW", e))?;
        let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), hmod, 0)
            .map_err(|e| api_err("SetWindowsHookExW(WH_MOUSE_LL)", e))?;
        let keyboard = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), hmod, 0) {
            Ok(k) => k,
            Err(e) => {
                let _ = UnhookWindowsHookEx(mouse);
                return Err(api_err("SetWindowsHookExW(WH_KEYBOARD_LL)", e));
            }
        };
        Ok(Hooks { mouse, keyboard })
    }
}

fn uninstall(h: &Hooks) {
    // SAFETY: handles came from SetWindowsHookExW on this thread.
    unsafe {
        let _ = UnhookWindowsHookEx(h.mouse);
        let _ = UnhookWindowsHookEx(h.keyboard);
    }
}

fn hook_thread_main<F>(
    make_handler: F,
    stats: Arc<SharedHookStats>,
    ready: std::sync::mpsc::Sender<WinResult<u32>>,
) where
    F: FnOnce() -> Box<dyn HookHandler>,
{
    // SAFETY: Win32 calls on the current thread.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        // Force creation of this thread's message queue before anyone posts to it.
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
    }
    STATE.with(|s| {
        *s.borrow_mut() = Some(ThreadState {
            handler: make_handler(),
            stats: stats.clone(),
            broken: false,
        })
    });
    let mut hooks = match install() {
        Ok(h) => h,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    // SAFETY: trivial getters / timer on this thread.
    let tid = unsafe { GetCurrentThreadId() };
    let timer = unsafe { SetTimer(None, 0, TICK_MS, None) };
    let _ = ready.send(Ok(tid));
    stats
        .last_event_tick
        .store(unsafe { GetTickCount() }, Relaxed);

    let mut ticks: u32 = 0;
    let mut last_reinstall = Instant::now();
    // A cursor left hidden by a previous run that ended suddenly comes back.
    show_system_cursors();
    let catcher = ScrollCatcher::create();
    let mut msg = MSG::default();
    loop {
        // SAFETY: standard message loop.
        let r = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if r.0 == 0 || r.0 == -1 {
            break;
        }
        match msg.message {
            WM_FLOWKVM_WAKE => {
                with_handler(|h| h.on_wake());
                if let Some(c) = &catcher {
                    c.update(with_handler(|h| h.is_remote()));
                }
            }
            WM_TIMER => {
                with_handler(|h| h.on_tick());
                if let Some(c) = &catcher {
                    c.update(with_handler(|h| h.is_remote()));
                }
                ticks = ticks.wrapping_add(1);
                if ticks.is_multiple_of(10)
                    && hooks_look_dead(&stats)
                    && last_reinstall.elapsed().as_secs() >= 5
                {
                    // Windows silently removes LL hooks whose callbacks time out (or after
                    // some session transitions). Re-install when input arrives but we see none.
                    uninstall(&hooks);
                    match install() {
                        Ok(h) => {
                            hooks = h;
                            stats.reinstalls.fetch_add(1, Relaxed);
                        }
                        Err(_) => break,
                    }
                    stats
                        .last_event_tick
                        .store(unsafe { GetTickCount() }, Relaxed);
                    last_reinstall = Instant::now();
                }
            }
            _ => unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            },
        }
    }
    unsafe {
        let _ = KillTimer(None, timer);
    }
    show_system_cursors();
    uninstall(&hooks);
    STATE.with(|s| *s.borrow_mut() = None);
}

fn hooks_look_dead(stats: &SharedHookStats) -> bool {
    let mut lii = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: valid out pointer.
    if !unsafe { GetLastInputInfo(&mut lii) }.as_bool() {
        return false;
    }
    let seen = stats.last_event_tick.load(Relaxed);
    // System saw input more than 2 s after the last event our hooks saw.
    lii.dwTime.wrapping_sub(seen) as i32 > 2000
}

/// Touchpad scrolling while another PC has the pointer. Windows turns precision touchpad
/// gestures (two-finger scrolling, pinch) into scroll messages for the window under the
/// pointer; they never pass through the low-level mouse hook. So while the pointer is
/// elsewhere, an invisible window sits under the parked cursor, catches those messages and
/// hands them to the router like wheel turns (and nothing scrolls on this PC).
struct ScrollCatcher {
    hwnd: windows::Win32::Foundation::HWND,
    shown: std::cell::Cell<bool>,
}

impl ScrollCatcher {
    const SIZE: i32 = 160;

    fn create() -> Option<Self> {
        use windows::core::w;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, RegisterClassW, SetLayeredWindowAttributes, LWA_ALPHA, WNDCLASSW,
            WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        };
        // SAFETY: plain window creation on this (message-pumping) thread.
        unsafe {
            let hinst = GetModuleHandleW(None).ok()?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(catcher_proc),
                hInstance: hinst.into(),
                lpszClassName: w!("FlowKVMScrollCatcher"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                w!("FlowKVMScrollCatcher"),
                w!(""),
                WS_POPUP,
                0,
                0,
                Self::SIZE,
                Self::SIZE,
                None,
                None,
                windows::Win32::Foundation::HINSTANCE(hinst.0),
                None,
            )
            .ok()?;
            // Three- and four-finger gestures, read from the touchpad itself.
            super::gestures::register(hwnd);
            // Nearly invisible (fully transparent windows don't receive mouse messages).
            let _ = SetLayeredWindowAttributes(
                hwnd,
                windows::Win32::Foundation::COLORREF(0),
                1,
                LWA_ALPHA,
            );
            Some(Self {
                hwnd,
                shown: std::cell::Cell::new(false),
            })
        }
    }

    /// Show it under the cursor while the pointer is on another PC; hide it otherwise. The
    /// cursor itself is hidden meanwhile, so only the PC that has the pointer shows one.
    fn update(&self, remote: bool) {
        if remote != self.shown.get() {
            if remote {
                hide_system_cursors();
            } else {
                show_system_cursors();
            }
        }
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetCursorPos, SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW,
            SW_HIDE,
        };
        // SAFETY: our own window, on its thread.
        unsafe {
            if remote {
                let mut p = POINT::default();
                if GetCursorPos(&mut p).is_ok() {
                    let half = Self::SIZE / 2;
                    let _ = SetWindowPos(
                        self.hwnd,
                        HWND_TOPMOST,
                        p.x - half,
                        p.y - half,
                        Self::SIZE,
                        Self::SIZE,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    self.shown.set(true);
                }
            } else if self.shown.replace(false) {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
}

thread_local! {
    static LAST_REMOTE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static GESTURES: RefCell<super::gestures::Gestures> = RefCell::new(Default::default());
}

/// A touchpad gesture made while the pointer is on another PC: press its shortcut there.
fn send_gesture(g: super::gestures::Gesture) {
    let keys = super::gestures::gesture_keys(g);
    let code = |k: u16| Some(flowkvm_protocol::KeyCode::kb(k));
    for &k in keys {
        with_handler(|h| h.on_hid_key(code(k), false));
    }
    for &k in keys.iter().rev() {
        with_handler(|h| h.on_hid_key(code(k), true));
    }
}

/// The pointer just moved to or from another PC: wake this thread's loop, which updates the
/// cursor and the scroll catcher right after the hook returns (not inside it).
fn note_remote_change() {
    let remote = with_handler(|h| h.is_remote());
    if LAST_REMOTE.with(|l| l.replace(remote)) != remote {
        // SAFETY: posting to our own thread.
        unsafe {
            let _ = PostThreadMessageW(GetCurrentThreadId(), WM_FLOWKVM_WAKE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Every standard cursor shape, replaced by an invisible one while the pointer is elsewhere.
const CURSOR_IDS: [u32; 14] = [
    32512, 32513, 32514, 32515, 32516, 32642, 32643, 32644, 32645, 32646, 32648, 32649, 32650,
    32651,
];

fn hide_system_cursors() {
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateCursor, SetSystemCursor, SYSTEM_CURSOR_ID,
    };
    let and = [0xFFu8; 32 * 4];
    let xor = [0u8; 32 * 4];
    // SAFETY: masks are 32x32 monochrome (4 bytes a row); SetSystemCursor takes ownership.
    unsafe {
        let Ok(hinst) = GetModuleHandleW(None) else {
            return;
        };
        for id in CURSOR_IDS {
            if let Ok(c) = CreateCursor(
                windows::Win32::Foundation::HINSTANCE(hinst.0),
                0,
                0,
                32,
                32,
                and.as_ptr() as *const _,
                xor.as_ptr() as *const _,
            ) {
                let _ = SetSystemCursor(c, SYSTEM_CURSOR_ID(id));
            }
        }
    }
}

/// Put the user's cursors back (reloads the cursor scheme).
fn show_system_cursors() {
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_SETCURSORS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    // SAFETY: no pointers.
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_SETCURSORS,
            0,
            None,
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
}

unsafe extern "system" fn catcher_proc(
    hwnd: windows::Win32::Foundation::HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    use windows::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, MA_NOACTIVATE, WM_MOUSEACTIVATE,
    };
    match msg {
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xffff) as u16 as i16 as i32;
            let axis = if msg == WM_MOUSEWHEEL {
                WheelAxis::Vertical
            } else {
                WheelAxis::Horizontal
            };
            with_handler(|h| {
                h.on_mouse(RawMouse::Wheel {
                    axis,
                    delta,
                    x: 0,
                    y: 0,
                })
            });
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // WM_INPUT: touchpad reports (only while the pointer is elsewhere).
        0x00FF => {
            if LAST_REMOTE.with(|l| l.get()) {
                if let Some(g) = GESTURES.with(|x| x.borrow_mut().on_input(lparam)) {
                    send_gesture(g);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn with_handler<R: Default>(f: impl FnOnce(&mut dyn HookHandler) -> R) -> R {
    STATE.with(|s| {
        let Ok(mut guard) = s.try_borrow_mut() else {
            return R::default();
        };
        let Some(st) = guard.as_mut() else {
            return R::default();
        };
        if st.broken {
            return R::default();
        }
        match std::panic::catch_unwind(AssertUnwindSafe(|| f(st.handler.as_mut()))) {
            Ok(r) => r,
            Err(_) => {
                // A panicking router must never wedge input: fall back to pass-through forever.
                st.broken = true;
                st.stats.handler_panics.fetch_add(1, Relaxed);
                R::default()
            }
        }
    })
}

fn record(start: Instant, kind_mouse: bool) {
    let us = start.elapsed().as_micros() as u64;
    STATE.with(|s| {
        if let Ok(g) = s.try_borrow() {
            if let Some(st) = g.as_ref() {
                if kind_mouse {
                    st.stats.mouse_events.fetch_add(1, Relaxed);
                } else {
                    st.stats.key_events.fetch_add(1, Relaxed);
                }
                st.stats.max_callback_us.fetch_max(us, Relaxed);
            }
        }
    });
}

fn note_event(injected: bool) {
    STATE.with(|s| {
        if let Ok(g) = s.try_borrow() {
            if let Some(st) = g.as_ref() {
                // SAFETY: trivial getter.
                st.stats
                    .last_event_tick
                    .store(unsafe { GetTickCount() }, Relaxed);
                if injected {
                    st.stats.injected_ignored.fetch_add(1, Relaxed);
                }
            }
        }
    });
}

fn parse_mouse(msg: u32, ms: &MSLLHOOKSTRUCT) -> Option<RawMouse> {
    let (x, y) = (ms.pt.x, ms.pt.y);
    let hi = (ms.mouseData >> 16) as u16;
    let button = |b: MouseButton, down: bool| {
        Some(RawMouse::Button {
            button: b,
            down,
            x,
            y,
        })
    };
    match msg {
        WM_MOUSEMOVE => Some(RawMouse::Move { x, y }),
        WM_LBUTTONDOWN => button(MouseButton::Left, true),
        WM_LBUTTONUP => button(MouseButton::Left, false),
        WM_RBUTTONDOWN => button(MouseButton::Right, true),
        WM_RBUTTONUP => button(MouseButton::Right, false),
        WM_MBUTTONDOWN => button(MouseButton::Middle, true),
        WM_MBUTTONUP => button(MouseButton::Middle, false),
        WM_XBUTTONDOWN | WM_XBUTTONUP => {
            let b = if hi == XBUTTON1 {
                MouseButton::X1
            } else {
                MouseButton::X2
            };
            button(b, msg == WM_XBUTTONDOWN)
        }
        WM_MOUSEWHEEL => Some(RawMouse::Wheel {
            axis: WheelAxis::Vertical,
            delta: hi as i16 as i32,
            x,
            y,
        }),
        WM_MOUSEHWHEEL => Some(RawMouse::Wheel {
            axis: WheelAxis::Horizontal,
            delta: hi as i16 as i32,
            x,
            y,
        }),
        _ => None,
    }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let start = Instant::now();
        // SAFETY: for HC_ACTION, lparam points to a valid MSLLHOOKSTRUCT.
        let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        let injected = ms.flags & (LLMHF_INJECTED | LLMHF_LOWER_IL_INJECTED) != 0;
        note_event(injected);
        if !injected {
            if let Some(ev) = parse_mouse(wparam.0 as u32, ms) {
                let suppress = with_handler(|h| h.on_mouse(ev));
                note_remote_change();
                record(start, true);
                if suppress {
                    return LRESULT(1);
                }
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let start = Instant::now();
        // SAFETY: for HC_ACTION, lparam points to a valid KBDLLHOOKSTRUCT.
        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let flags = kb.flags.0;
        let injected = flags & (LLKHF_INJECTED | LLKHF_LOWER_IL_INJECTED) != 0;
        note_event(injected);
        let msg = wparam.0 as u32;
        if !injected && matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP) {
            let ev = RawKey {
                vk: (kb.vkCode & 0xff) as u16,
                // Keep bit 0x200: Windows marks the fake Left Ctrl it sends before AltGr with it.
                scan: (kb.scanCode & 0x3ff) as u16,
                extended: flags & LLKHF_EXTENDED != 0,
                up: flags & LLKHF_UP != 0,
            };
            let suppress = with_handler(|h| h.on_key(ev));
            note_remote_change();
            record(start, false);
            if suppress {
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}
