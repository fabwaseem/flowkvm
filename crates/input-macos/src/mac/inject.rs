//! Input injection with `CGEventPost`.
//!
//! Lessons from other KVMs built in: double-clicks need `kCGMouseEventClickState`; every press
//! needs a fresh `kCGMouseEventNumber` (macOS 27 won't focus windows otherwise); moves while a
//! button is held must be `*Dragged` events; modifier keys are `FlagsChanged` events and every
//! event carries the current modifier flags; Caps Lock only changes through IOKit.

use super::display::{clamp_to_displays, cursor_pos, display_rects};
use super::ffi::*;
use super::FLOWKVM_USER_DATA;
use flowkvm_protocol::keys::{hid, lock, macos as kmap};
use flowkvm_protocol::{InputEvent, KeyCode, MouseButton, MoveMode, WheelAxis};
use std::time::{Duration, Instant};

const DOUBLE_CLICK_DISTANCE: f64 = 5.0;

struct Click {
    at: Instant,
    pos: CGPoint,
    button: MouseButton,
    count: i64,
}

/// Converts protocol events into CGEvents and posts them.
pub struct Injector {
    source: Option<CfOwned>,
    rects: Vec<CGRect>,
    pos: CGPoint,
    /// Held mouse buttons ([`MouseButton::bit`]).
    buttons: u8,
    /// Held modifier keys (bit per HID usage 0xE0..=0xE7).
    mods: u8,
    click: Option<Click>,
    click_count_for_up: [i64; 5],
    event_number: i64,
    wheel_acc: [i32; 2],
    double_click: Duration,
    pub failures: u64,
}

// SAFETY: the event source is only used by the thread that owns the injector.
unsafe impl Send for Injector {}

impl Default for Injector {
    fn default() -> Self {
        Self::new()
    }
}

impl Injector {
    pub fn new() -> Self {
        // SAFETY: creating an event source has no preconditions.
        let source =
            CfOwned::new(unsafe { CGEventSourceCreate(kCGEventSourceStateCombinedSessionState) });
        if let Some(s) = &source {
            // Don't suppress the local mouse for 0.25 s after each injected event.
            // SAFETY: valid source.
            unsafe { CGEventSourceSetLocalEventsSuppressionInterval(s.0, 0.0) };
        }
        let (x, y) = cursor_pos();
        Self {
            source,
            rects: display_rects(),
            pos: CGPoint { x, y },
            buttons: 0,
            mods: 0,
            click: None,
            click_count_for_up: [1; 5],
            event_number: 1,
            wheel_acc: [0; 2],
            double_click: system_double_click_interval(),
            failures: 0,
        }
    }

    /// Re-read display bounds after a display change.
    pub fn refresh_desktop(&mut self) {
        self.rects = display_rects();
    }

    fn src(&self) -> CGEventSourceRef {
        self.source.as_ref().map_or(std::ptr::null_mut(), |s| s.0)
    }

    /// Modifier flags for the keys we hold, plus Caps Lock as the system reports it.
    fn flags(&self) -> u64 {
        let mut f = 0u64;
        let held = |usage: u16| self.mods & (1 << (usage - 0xE0)) != 0;
        if held(0xE0) {
            f |= kCGEventFlagMaskControl | NX_DEVICELCTLKEYMASK;
        }
        if held(0xE4) {
            f |= kCGEventFlagMaskControl | NX_DEVICERCTLKEYMASK;
        }
        if held(0xE1) {
            f |= kCGEventFlagMaskShift | NX_DEVICELSHIFTKEYMASK;
        }
        if held(0xE5) {
            f |= kCGEventFlagMaskShift | NX_DEVICERSHIFTKEYMASK;
        }
        if held(0xE2) {
            f |= kCGEventFlagMaskAlternate | NX_DEVICELALTKEYMASK;
        }
        if held(0xE6) {
            f |= kCGEventFlagMaskAlternate | NX_DEVICERALTKEYMASK;
        }
        if held(0xE3) {
            f |= kCGEventFlagMaskCommand | NX_DEVICELCMDKEYMASK;
        }
        if held(0xE7) {
            f |= kCGEventFlagMaskCommand | NX_DEVICERCMDKEYMASK;
        }
        if lock_state() & lock::CAPS != 0 {
            f |= kCGEventFlagMaskAlphaShift;
        }
        f | kCGEventFlagMaskNonCoalesced
    }

    /// Tag, post and release an event. Returns false if it couldn't be created.
    fn post(&mut self, ev: CGEventRef) -> bool {
        if ev.is_null() {
            self.failures += 1;
            return false;
        }
        // SAFETY: ev is a valid event we own.
        unsafe {
            CGEventSetIntegerValueField(ev, kCGEventSourceUserData, FLOWKVM_USER_DATA);
            CGEventPost(kCGHIDEventTap, ev);
            CFRelease(ev);
        }
        true
    }

    fn move_to(&mut self, p: CGPoint) -> bool {
        let p = clamp_to_displays(p, &self.rects);
        let (dx, dy) = (p.x - self.pos.x, p.y - self.pos.y);
        let (ty, button) = if self.buttons & MouseButton::Left.bit() != 0 {
            (kCGEventLeftMouseDragged, kCGMouseButtonLeft)
        } else if self.buttons & MouseButton::Right.bit() != 0 {
            (kCGEventRightMouseDragged, kCGMouseButtonRight)
        } else if self.buttons != 0 {
            (kCGEventOtherMouseDragged, kCGMouseButtonCenter)
        } else {
            (kCGEventMouseMoved, kCGMouseButtonLeft)
        };
        let flags = self.flags();
        // SAFETY: plain CG calls on a fresh event.
        let ev = unsafe {
            let ev = CGEventCreateMouseEvent(self.src(), ty, p, button);
            if !ev.is_null() {
                // Games and 3D apps read deltas, not positions.
                CGEventSetIntegerValueField(ev, kCGMouseEventDeltaX, dx.round() as i64);
                CGEventSetIntegerValueField(ev, kCGMouseEventDeltaY, dy.round() as i64);
                CGEventSetFlags(ev, flags);
            }
            ev
        };
        self.pos = p;
        self.post(ev)
    }

    fn button(&mut self, button: MouseButton, down: bool) -> bool {
        // Use the real cursor position: the Mac's own mouse may have moved it.
        let (x, y) = cursor_pos();
        let pos = CGPoint { x, y };
        self.pos = pos;
        let idx = button as usize - 1;
        let count = if down {
            let now = Instant::now();
            let count = match &self.click {
                Some(c)
                    if c.button == button
                        && now.duration_since(c.at) <= self.double_click
                        && (c.pos.x - pos.x).abs() <= DOUBLE_CLICK_DISTANCE
                        && (c.pos.y - pos.y).abs() <= DOUBLE_CLICK_DISTANCE =>
                {
                    (c.count % 3) + 1
                }
                _ => 1,
            };
            self.click = Some(Click {
                at: now,
                pos,
                button,
                count,
            });
            self.event_number += 1;
            self.click_count_for_up[idx] = count;
            self.buttons |= button.bit();
            count
        } else {
            self.buttons &= !button.bit();
            self.click_count_for_up[idx]
        };
        let (ty, cg_button, number) = match (button, down) {
            (MouseButton::Left, true) => (kCGEventLeftMouseDown, kCGMouseButtonLeft, 0),
            (MouseButton::Left, false) => (kCGEventLeftMouseUp, kCGMouseButtonLeft, 0),
            (MouseButton::Right, true) => (kCGEventRightMouseDown, kCGMouseButtonRight, 1),
            (MouseButton::Right, false) => (kCGEventRightMouseUp, kCGMouseButtonRight, 1),
            (b, d) => (
                if d {
                    kCGEventOtherMouseDown
                } else {
                    kCGEventOtherMouseUp
                },
                kCGMouseButtonCenter,
                match b {
                    MouseButton::Middle => 2,
                    MouseButton::X1 => 3,
                    _ => 4,
                },
            ),
        };
        let flags = self.flags();
        let event_number = self.event_number;
        // SAFETY: plain CG calls on a fresh event.
        let ev = unsafe {
            let ev = CGEventCreateMouseEvent(self.src(), ty, pos, cg_button);
            if !ev.is_null() {
                CGEventSetIntegerValueField(ev, kCGMouseEventButtonNumber, number);
                CGEventSetIntegerValueField(ev, kCGMouseEventClickState, count);
                CGEventSetIntegerValueField(ev, kCGMouseEventNumber, event_number);
                CGEventSetFlags(ev, flags);
            }
            ev
        };
        self.post(ev)
    }

    fn wheel(&mut self, axis: WheelAxis, delta: i32, continuous: bool) -> bool {
        let i = axis as usize;
        let (units, amount) = if continuous {
            // Touchpad-style input: scroll by pixels (one 120-unit notch ≈ 40 px).
            (kCGScrollEventUnitPixel, delta / 3)
        } else {
            // Wheel notches: 120 = one line step; keep the remainder of hi-res wheels.
            self.wheel_acc[i] += delta;
            let lines = self.wheel_acc[i] / 120;
            self.wheel_acc[i] -= lines * 120;
            (kCGScrollEventUnitLine, lines)
        };
        if amount == 0 {
            return true;
        }
        // Windows: positive = up / right. macOS: wheel 1 positive = up, wheel 2 positive = left.
        let (w1, w2) = match axis {
            WheelAxis::Vertical => (amount, 0),
            WheelAxis::Horizontal => (0, -amount),
        };
        let flags = self.flags();
        // SAFETY: plain CG calls.
        let ev = unsafe {
            let ev = CGEventCreateScrollWheelEvent2(self.src(), units, 2, w1, w2, 0);
            if !ev.is_null() {
                CGEventSetFlags(ev, flags);
            }
            ev
        };
        self.post(ev)
    }

    fn key(&mut self, code: KeyCode, up: bool, repeat: bool) -> bool {
        // Caps Lock toggles through IOKit; posted Caps Lock key events don't change it.
        if code == hid::CAPS_LOCK {
            if !up && !repeat {
                set_caps_lock(lock_state() & lock::CAPS == 0);
            }
            return true;
        }
        if code.is_modifier() {
            let bit = 1u8 << (code.usage - 0xE0);
            if up {
                self.mods &= !bit;
            } else {
                self.mods |= bit;
            }
            let Some(kvk) = kmap::from_hid(code) else {
                return true;
            };
            let flags = self.flags();
            // SAFETY: plain CG calls.
            let ev = unsafe {
                let ev = CGEventCreateKeyboardEvent(self.src(), kvk, !up);
                if !ev.is_null() {
                    CGEventSetType(ev, kCGEventFlagsChanged);
                    CGEventSetFlags(ev, flags);
                }
                ev
            };
            return self.post(ev);
        }
        if let Some(nx) = kmap::media_from_hid(code) {
            if !repeat {
                post_media_key(nx, !up);
            }
            return true;
        }
        let Some(kvk) = kmap::from_hid(code) else {
            // A key the Mac doesn't have: nothing to type, nothing blocked.
            return true;
        };
        let mut flags = self.flags();
        if is_function_key(kvk) {
            flags |= kCGEventFlagMaskSecondaryFn;
        }
        if is_arrow(kvk) {
            flags |= kCGEventFlagMaskNumericPad | kCGEventFlagMaskSecondaryFn;
        }
        // SAFETY: plain CG calls.
        let ev = unsafe {
            let ev = CGEventCreateKeyboardEvent(self.src(), kvk, !up);
            if !ev.is_null() {
                CGEventSetFlags(ev, flags);
                if repeat {
                    CGEventSetIntegerValueField(ev, kCGKeyboardEventAutorepeat, 1);
                }
            }
            ev
        };
        self.post(ev)
    }

    /// Post a batch. Returns how many events were handled (keys the Mac lacks count as
    /// handled: nothing was blocked).
    pub fn inject(&mut self, events: &[InputEvent]) -> usize {
        let mut ok = 0;
        for e in events {
            let done = match e {
                InputEvent::Move(m) => match m.mode {
                    MoveMode::Absolute => self.move_to(CGPoint {
                        x: m.x as f64,
                        y: m.y as f64,
                    }),
                    MoveMode::Relative => {
                        let (x, y) = cursor_pos();
                        self.pos = CGPoint { x, y };
                        self.move_to(CGPoint {
                            x: x + m.x as f64,
                            y: y + m.y as f64,
                        })
                    }
                },
                InputEvent::Button(b) => self.button(b.button, b.down),
                InputEvent::Wheel(w) => self.wheel(w.axis, w.delta, w.continuous),
                InputEvent::Key(k) => self.key(k.code, k.up, k.repeat),
            };
            ok += done as usize;
        }
        ok
    }

    /// Match Caps Lock to `want` ([`lock`] bits). Macs have no Num/Scroll Lock. Returns the
    /// bits that were toggled.
    pub fn sync_locks(&mut self, want: u8) -> u8 {
        let have = lock_state() & lock::CAPS;
        if have != want & lock::CAPS && set_caps_lock(want & lock::CAPS != 0) {
            return lock::CAPS;
        }
        0
    }
}

fn is_function_key(kvk: u16) -> bool {
    matches!(
        kvk,
        0x7A | 0x78
            | 0x63
            | 0x76
            | 0x60
            | 0x61
            | 0x62
            | 0x64
            | 0x65
            | 0x6D
            | 0x67
            | 0x6F
            | 0x69
            | 0x6B
            | 0x71
            | 0x6A
            | 0x40
            | 0x4F
            | 0x50
            | 0x5A
            | 0x72
            | 0x73
            | 0x74
            | 0x75
            | 0x77
            | 0x79
    )
}

fn is_arrow(kvk: u16) -> bool {
    (0x7B..=0x7E).contains(&kvk)
}

/// Caps Lock as the system sees it, plus Num Lock reported as on (a Mac keypad always types
/// digits), so a Mac in control never switches a Windows keypad to navigation.
pub fn lock_state() -> u8 {
    // SAFETY: plain query.
    let flags = unsafe { CGEventSourceFlagsState(kCGEventSourceStateHIDSystemState) };
    let mut bits = lock::NUM;
    if flags & kCGEventFlagMaskAlphaShift != 0 {
        bits |= lock::CAPS;
    }
    bits
}

extern "C" {
    static mach_task_self_: u32;
}

/// Turn Caps Lock on or off through the HID system.
fn set_caps_lock(on: bool) -> bool {
    // SAFETY: standard IOKit sequence; every object we get is released.
    unsafe {
        let matching = IOServiceMatching(c"IOHIDSystem".as_ptr());
        if matching.is_null() {
            return false;
        }
        // Consumes `matching`.
        let service = IOServiceGetMatchingService(0, matching);
        if service == 0 {
            return false;
        }
        let mut conn: io_connect_t = 0;
        let r = IOServiceOpen(service, mach_task_self_, kIOHIDParamConnectType, &mut conn);
        IOObjectRelease(service);
        if r != 0 {
            return false;
        }
        let r = IOHIDSetModifierLockState(conn, kIOHIDCapsLockState, on);
        IOServiceClose(conn);
        r == 0
    }
}

/// System double-click interval (`com.apple.mouse.doubleClickThreshold`), default 0.5 s.
fn system_double_click_interval() -> Duration {
    std::process::Command::new("defaults")
        .args(["read", "-g", "com.apple.mouse.doubleClickThreshold"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|s| (0.1..=5.0).contains(s))
        .map(Duration::from_secs_f64)
        .unwrap_or(Duration::from_millis(500))
}

/// Media keys are system-defined events built through NSEvent.
fn post_media_key(nx: u8, down: bool) {
    use objc2::encode::{Encode, Encoding, RefEncode};
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};

    #[repr(C)]
    struct Point {
        x: f64,
        y: f64,
    }
    // SAFETY: matches the layout and type encoding of NSPoint/CGPoint.
    unsafe impl Encode for Point {
        const ENCODING: Encoding = Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
    }
    #[repr(C)]
    struct OpaqueCgEvent {
        _p: [u8; 0],
    }
    // SAFETY: CGEventRef is a pointer to the opaque struct __CGEvent.
    unsafe impl RefEncode for OpaqueCgEvent {
        const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CGEvent", &[]));
    }

    let flags: usize = if down { 0xA00 } else { 0xB00 };
    let data1: isize = ((nx as isize) << 16) | ((if down { 0xA } else { 0xB }) << 8);
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: documented NSEvent factory; the returned event is autoreleased.
        unsafe {
            let ev: *mut AnyObject = msg_send![
                class!(NSEvent),
                otherEventWithType: 14usize,
                location: Point { x: 0.0, y: 0.0 },
                modifierFlags: flags,
                timestamp: 0.0f64,
                windowNumber: 0isize,
                context: std::ptr::null_mut::<AnyObject>(),
                subtype: 8i16,
                data1: data1,
                data2: -1isize
            ];
            if ev.is_null() {
                return;
            }
            let cg: *mut OpaqueCgEvent = msg_send![ev, CGEvent];
            if !cg.is_null() {
                CGEventSetIntegerValueField(
                    cg as CGEventRef,
                    kCGEventSourceUserData,
                    FLOWKVM_USER_DATA,
                );
                CGEventPost(kCGHIDEventTap, cg as CGEventRef);
            }
        }
    });
}
