//! Input capture with a CGEventTap on a dedicated CFRunLoop thread.
//!
//! The tap callback never blocks: it converts the event, asks the handler whether to swallow
//! it, and returns. macOS disables taps that are slow (or after some system events); the
//! callback and a 100 ms tick both re-enable it. Our own injected events (tagged with
//! [`FLOWKVM_USER_DATA`]) always pass through untouched.
//!
//! While another PC has control the cursor is detached from the mouse and stays parked; each
//! event's movement (kCGMouseEventDeltaX/Y) is reported as "parking spot + this movement",
//! exactly what the router expects. Reading the event's location instead would race with
//! events already in flight when the cursor was parked, and throw the pointer back.
#![allow(non_upper_case_globals)] // Apple's kCG* names are matched in patterns

use super::display::{is_detached, park, set_detached, warp_back};
use super::ffi::*;
use super::FLOWKVM_USER_DATA;
use crate::{HookHandler, HookStats, MacError, MacResult, RawMouse};
use flowkvm_protocol::keys::{hid, macos as kmap};
use flowkvm_protocol::{KeyCode, MouseButton, WheelAxis};
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Shared counters readable from any thread.
#[derive(Default)]
pub struct SharedHookStats {
    pub mouse_events: AtomicU64,
    pub key_events: AtomicU64,
    pub injected_ignored: AtomicU64,
    pub reinstalls: AtomicU64,
    pub handler_panics: AtomicU64,
    pub max_callback_us: AtomicU64,
    /// The event tap exists (false when macOS denied Input Monitoring / Accessibility).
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

struct ThreadState {
    handler: Box<dyn HookHandler>,
    stats: Arc<SharedHookStats>,
    tap: CFMachPortRef,
}

thread_local! {
    static STATE: RefCell<Option<ThreadState>> = const { RefCell::new(None) };
}

/// Run-loop handles of a live capture thread (cleared when it stops).
#[derive(Clone, Copy)]
struct LoopHandles {
    run_loop: usize,
    wake_source: usize,
}

/// Wakes the capture thread so its handler can process queued commands.
#[derive(Clone)]
pub struct HookWaker {
    handles: Arc<Mutex<Option<LoopHandles>>>,
}

impl HookWaker {
    pub fn wake(&self) {
        if let Some(h) = *self.handles.lock().unwrap() {
            // SAFETY: handles are valid while present (removed before the loop is torn down).
            unsafe {
                CFRunLoopSourceSignal(h.wake_source as CFRunLoopSourceRef);
                CFRunLoopWakeUp(h.run_loop as CFRunLoopRef);
            }
        }
    }
}

/// Running capture thread. Dropping it stops the thread and removes the tap.
pub struct HookThread {
    handles: Arc<Mutex<Option<LoopHandles>>>,
    join: Option<std::thread::JoinHandle<()>>,
    pub stats: Arc<SharedHookStats>,
}

impl HookThread {
    /// Start the capture thread. `make_handler` runs on the new thread.
    pub fn spawn<F>(make_handler: F) -> MacResult<Self>
    where
        F: FnOnce() -> Box<dyn HookHandler> + Send + 'static,
    {
        let stats = Arc::new(SharedHookStats::default());
        let handles: Arc<Mutex<Option<LoopHandles>>> = Arc::new(Mutex::new(None));
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let st = stats.clone();
        let hs = handles.clone();
        let join = std::thread::Builder::new()
            .name("flowkvm-hook".into())
            .spawn(move || thread_main(make_handler, st, hs, tx))
            .map_err(|_| MacError::ThreadStart)?;
        rx.recv().map_err(|_| MacError::ThreadStart)?;
        Ok(Self {
            handles,
            join: Some(join),
            stats,
        })
    }

    pub fn waker(&self) -> HookWaker {
        HookWaker {
            handles: self.handles.clone(),
        }
    }

    /// True if the event tap is installed (capture works).
    pub fn capturing(&self) -> bool {
        self.stats.capturing.load(Relaxed)
    }

    pub fn stop(&mut self) {
        if let Some(j) = self.join.take() {
            if let Some(h) = self.handles.lock().unwrap().take() {
                // SAFETY: CFRunLoopStop may be called from any thread.
                unsafe { CFRunLoopStop(h.run_loop as CFRunLoopRef) };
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

const fn bit(t: u32) -> u64 {
    1u64 << t
}

const EVENT_MASK: u64 = bit(kCGEventLeftMouseDown)
    | bit(kCGEventLeftMouseUp)
    | bit(kCGEventRightMouseDown)
    | bit(kCGEventRightMouseUp)
    | bit(kCGEventMouseMoved)
    | bit(kCGEventLeftMouseDragged)
    | bit(kCGEventRightMouseDragged)
    | bit(kCGEventKeyDown)
    | bit(kCGEventKeyUp)
    | bit(kCGEventFlagsChanged)
    | bit(NX_SYSDEFINED)
    | bit(kCGEventScrollWheel)
    | bit(kCGEventOtherMouseDown)
    | bit(kCGEventOtherMouseUp)
    | bit(kCGEventOtherMouseDragged);

fn thread_main<F>(
    make_handler: F,
    stats: Arc<SharedHookStats>,
    handles: Arc<Mutex<Option<LoopHandles>>>,
    ready: std::sync::mpsc::Sender<()>,
) where
    F: FnOnce() -> Box<dyn HookHandler>,
{
    let handler = make_handler();
    // SAFETY: everything below is created, used and released on this thread.
    unsafe {
        let rl = CFRunLoopGetCurrent();
        let tap = CGEventTapCreate(
            kCGHIDEventTap,
            kCGHeadInsertEventTap,
            kCGEventTapOptionDefault,
            EVENT_MASK,
            tap_callback,
            std::ptr::null_mut(),
        );
        stats.capturing.store(!tap.is_null(), Relaxed);
        STATE.with(|s| {
            *s.borrow_mut() = Some(ThreadState {
                handler,
                stats: stats.clone(),
                tap,
            })
        });
        let tap_source = if tap.is_null() {
            std::ptr::null_mut()
        } else {
            let src = CFMachPortCreateRunLoopSource(std::ptr::null(), tap, 0);
            CFRunLoopAddSource(rl, src, kCFRunLoopCommonModes);
            CGEventTapEnable(tap, true);
            src
        };

        let mut ctx = CFRunLoopSourceContext {
            version: 0,
            info: std::ptr::null_mut(),
            retain: None,
            release: None,
            copy_description: None,
            equal: None,
            hash: None,
            schedule: None,
            cancel: None,
            perform: Some(on_wake),
        };
        let wake_source = CFRunLoopSourceCreate(std::ptr::null(), 0, &mut ctx);
        CFRunLoopAddSource(rl, wake_source, kCFRunLoopCommonModes);

        let timer = CFRunLoopTimerCreate(
            std::ptr::null(),
            CFAbsoluteTimeGetCurrent() + 0.1,
            0.1,
            0,
            0,
            on_timer,
            std::ptr::null_mut(),
        );
        CFRunLoopAddTimer(rl, timer, kCFRunLoopCommonModes);

        *handles.lock().unwrap() = Some(LoopHandles {
            run_loop: rl as usize,
            wake_source: wake_source as usize,
        });
        let _ = ready.send(());

        CFRunLoopRun();

        // Stopped: tear down in reverse order.
        handles.lock().unwrap().take();
        CFRunLoopTimerInvalidate(timer);
        CFRelease(timer);
        CFRunLoopRemoveSource(rl, wake_source, kCFRunLoopCommonModes);
        CFRelease(wake_source);
        if !tap.is_null() {
            CGEventTapEnable(tap, false);
            CFRunLoopRemoveSource(rl, tap_source, kCFRunLoopCommonModes);
            CFRelease(tap_source);
            CFMachPortInvalidate(tap);
            CFRelease(tap);
        }
        stats.capturing.store(false, Relaxed);
        STATE.with(|s| s.borrow_mut().take());
    }
}

fn with_handler<R: Default>(f: impl FnOnce(&mut dyn HookHandler, &SharedHookStats) -> R) -> R {
    STATE.with(|s| {
        let mut g = match s.try_borrow_mut() {
            Ok(g) => g,
            Err(_) => return R::default(), // re-entrant call: let the event through
        };
        let Some(st) = g.as_mut() else {
            return R::default();
        };
        let stats = st.stats.clone();
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            f(st.handler.as_mut(), &stats)
        })) {
            Ok(r) => r,
            Err(_) => {
                stats.handler_panics.fetch_add(1, Relaxed);
                R::default()
            }
        }
    })
}

unsafe extern "C" fn on_wake(_info: *mut c_void) {
    with_handler(|h, _| h.on_wake());
    follow_owner();
}

/// Detach the cursor while another PC has control, reattach when it comes back.
fn follow_owner() {
    set_detached(with_handler(|h, _| h.is_remote()));
}

unsafe extern "C" fn on_timer(_t: CFRunLoopTimerRef, _info: *mut c_void) {
    // Re-enable a tap macOS switched off (after a timeout, secure input, sleep...).
    STATE.with(|s| {
        if let Ok(g) = s.try_borrow() {
            if let Some(st) = g.as_ref() {
                // SAFETY: tap is valid for the life of the thread state.
                if !st.tap.is_null() && unsafe { !CGEventTapIsEnabled(st.tap) } {
                    unsafe { CGEventTapEnable(st.tap, true) };
                    st.stats.reinstalls.fetch_add(1, Relaxed);
                }
            }
        }
    });
    with_handler(|h, _| h.on_tick());
    follow_owner();
}

/// Device-dependent flag that tells whether a modifier key (by kVK) is now down.
fn modifier_mask(kvk: u16) -> Option<u64> {
    Some(match kvk {
        0x3B => NX_DEVICELCTLKEYMASK,
        0x3E => NX_DEVICERCTLKEYMASK,
        0x38 => NX_DEVICELSHIFTKEYMASK,
        0x3C => NX_DEVICERSHIFTKEYMASK,
        0x3A => NX_DEVICELALTKEYMASK,
        0x3D => NX_DEVICERALTKEYMASK,
        0x37 => NX_DEVICELCMDKEYMASK,
        0x36 => NX_DEVICERCMDKEYMASK,
        _ => return None,
    })
}

unsafe extern "C" fn tap_callback(
    _proxy: CGEventTapProxy,
    ty: u32,
    event: CGEventRef,
    _info: *mut c_void,
) -> CGEventRef {
    if ty == kCGEventTapDisabledByTimeout || ty == kCGEventTapDisabledByUserInput {
        STATE.with(|s| {
            if let Ok(g) = s.try_borrow() {
                if let Some(st) = g.as_ref() {
                    if !st.tap.is_null() {
                        CGEventTapEnable(st.tap, true);
                        st.stats.reinstalls.fetch_add(1, Relaxed);
                    }
                }
            }
        });
        return event;
    }
    if event.is_null() {
        return event;
    }
    if CGEventGetIntegerValueField(event, kCGEventSourceUserData) == FLOWKVM_USER_DATA {
        STATE.with(|s| {
            if let Ok(g) = s.try_borrow() {
                if let Some(st) = g.as_ref() {
                    st.stats.injected_ignored.fetch_add(1, Relaxed);
                }
            }
        });
        return event;
    }
    let started = Instant::now();
    let suppress = handle(ty, event);
    let us = started.elapsed().as_micros() as u64;
    STATE.with(|s| {
        if let Ok(g) = s.try_borrow() {
            if let Some(st) = g.as_ref() {
                st.stats.max_callback_us.fetch_max(us, Relaxed);
            }
        }
    });
    if suppress {
        std::ptr::null_mut()
    } else {
        event
    }
}

/// Convert one event and let the handler decide. Returns `true` to swallow it.
unsafe fn handle(ty: u32, event: CGEventRef) -> bool {
    let loc = CGEventGetLocation(event);
    let (x, y) = (loc.x.round() as i32, loc.y.round() as i32);
    match ty {
        kCGEventMouseMoved
        | kCGEventLeftMouseDragged
        | kCGEventRightMouseDragged
        | kCGEventOtherMouseDragged => {
            let (x, y) = if is_detached() {
                let (px, py) = park();
                (
                    px + CGEventGetIntegerValueField(event, kCGMouseEventDeltaX) as i32,
                    py + CGEventGetIntegerValueField(event, kCGMouseEventDeltaY) as i32,
                )
            } else {
                (x, y)
            };
            let swallowed = with_handler(|h, st| {
                st.mouse_events.fetch_add(1, Relaxed);
                h.on_mouse(RawMouse::Move { x, y })
            });
            let was_detached = is_detached();
            follow_owner();
            if swallowed && !was_detached && !is_detached() {
                // Control did not move but the event was swallowed: keep the cursor put.
                warp_back();
            }
            swallowed
        }
        kCGEventLeftMouseDown
        | kCGEventLeftMouseUp
        | kCGEventRightMouseDown
        | kCGEventRightMouseUp
        | kCGEventOtherMouseDown
        | kCGEventOtherMouseUp => {
            let down = matches!(
                ty,
                kCGEventLeftMouseDown | kCGEventRightMouseDown | kCGEventOtherMouseDown
            );
            let button = match ty {
                kCGEventLeftMouseDown | kCGEventLeftMouseUp => MouseButton::Left,
                kCGEventRightMouseDown | kCGEventRightMouseUp => MouseButton::Right,
                _ => match CGEventGetIntegerValueField(event, kCGMouseEventButtonNumber) {
                    2 => MouseButton::Middle,
                    3 => MouseButton::X1,
                    4 => MouseButton::X2,
                    _ => return false,
                },
            };
            with_handler(|h, st| {
                st.mouse_events.fetch_add(1, Relaxed);
                h.on_mouse(RawMouse::Button { button, down, x, y })
            })
        }
        kCGEventScrollWheel => {
            let continuous =
                CGEventGetIntegerValueField(event, kCGScrollWheelEventIsContinuous) != 0;
            let (v, hz) = if continuous {
                // Pixels → 120-per-notch units (inverse of the injector's /3).
                (
                    CGEventGetIntegerValueField(event, kCGScrollWheelEventPointDeltaAxis1) * 3,
                    CGEventGetIntegerValueField(event, kCGScrollWheelEventPointDeltaAxis2) * 3,
                )
            } else {
                (
                    CGEventGetIntegerValueField(event, kCGScrollWheelEventDeltaAxis1) * 120,
                    CGEventGetIntegerValueField(event, kCGScrollWheelEventDeltaAxis2) * 120,
                )
            };
            let mut swallowed = false;
            for (axis, delta) in [(WheelAxis::Vertical, v), (WheelAxis::Horizontal, -hz)] {
                if delta != 0 {
                    swallowed |= with_handler(|h, st| {
                        st.mouse_events.fetch_add(1, Relaxed);
                        h.on_mouse(RawMouse::Wheel {
                            axis,
                            delta: delta.clamp(-120 * 50, 120 * 50) as i32,
                            x,
                            y,
                        })
                    });
                }
            }
            // A pure zero-delta event (momentum end) follows the current owner.
            if v == 0 && hz == 0 {
                swallowed = with_handler(|h, _| {
                    h.on_mouse(RawMouse::Wheel {
                        axis: WheelAxis::Vertical,
                        delta: 0,
                        x,
                        y,
                    })
                });
            }
            swallowed
        }
        kCGEventKeyDown | kCGEventKeyUp => {
            let kvk = CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode) as u16;
            let up = ty == kCGEventKeyUp;
            key(kmap::to_hid(kvk), up)
        }
        kCGEventFlagsChanged => {
            let kvk = CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode) as u16;
            if kvk == 0x39 {
                // Caps Lock reports one change per toggle: forward a full press.
                let a = key(Some(hid::CAPS_LOCK), false);
                let b = key(Some(hid::CAPS_LOCK), true);
                return a || b;
            }
            let Some(mask) = modifier_mask(kvk) else {
                return false; // Fn and other flags: leave them to macOS
            };
            let down = CGEventGetFlags(event) & mask != 0;
            key(kmap::to_hid(kvk), !down)
        }
        NX_SYSDEFINED => match media_key(event) {
            Some((code, up)) => key(Some(code), up),
            None => false,
        },
        _ => false,
    }
}

fn key(code: Option<KeyCode>, up: bool) -> bool {
    with_handler(|h, st| {
        st.key_events.fetch_add(1, Relaxed);
        h.on_hid_key(code, up)
    })
}

/// Media key (play, volume...) carried by a system-defined event.
unsafe fn media_key(event: CGEventRef) -> Option<(KeyCode, bool)> {
    use objc2::encode::{Encoding, RefEncode};
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};

    #[repr(C)]
    struct OpaqueCgEvent {
        _p: [u8; 0],
    }
    // SAFETY: CGEventRef is a pointer to the opaque struct __CGEvent.
    unsafe impl RefEncode for OpaqueCgEvent {
        const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CGEvent", &[]));
    }

    objc2::rc::autoreleasepool(|_| {
        let ns: *mut AnyObject =
            msg_send![class!(NSEvent), eventWithCGEvent: event as *mut OpaqueCgEvent];
        if ns.is_null() {
            return None;
        }
        let subtype: i16 = msg_send![ns, subtype];
        if subtype != 8 {
            return None;
        }
        let data1: isize = msg_send![ns, data1];
        let nx = ((data1 as usize & 0xFFFF_0000) >> 16) as u8;
        let state = (data1 as usize & 0xFF00) >> 8;
        let up = state != 0xA;
        kmap::media_to_hid(nx).map(|c| (c, up))
    })
}
