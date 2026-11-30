//! Input injection: XTest on X11, a uinput virtual keyboard + absolute pointer elsewhere.

use super::display::desktop_bounds;
use super::uinput::{self, Device};
use super::x11::X11;
use super::{session, Session};
use flowkvm_protocol::keys::{evdev, lock};
use flowkvm_protocol::{InputEvent, KeyCode, MouseButton, MoveMode, WheelAxis};
use x11rb::protocol::xkb::ConnectionExt as _;
use x11rb::protocol::xproto::ConnectionExt as _;
use x11rb::protocol::xtest::ConnectionExt as _;

const KEY_PRESS: u8 = 2;
const KEY_RELEASE: u8 = 3;
const BUTTON_PRESS: u8 = 4;
const BUTTON_RELEASE: u8 = 5;
const MOTION_NOTIFY: u8 = 6;
const KEY_CAPSLOCK: u16 = 58;
const KEY_NUMLOCK: u16 = 69;

enum Backend {
    X11(Box<X11>),
    Uinput {
        keyboard: Device,
        pointer: Device,
        bounds: (i32, i32, i32, i32),
    },
    /// Neither X11 nor /dev/uinput is available: nothing can be injected.
    None(String),
}

/// Injects protocol events on Linux.
pub struct Injector {
    backend: Backend,
    /// Last absolute position (uinput relative moves are applied to it).
    pos: (i32, i32),
    wheel_acc: [i32; 2],
    pub failures: u64,
}

impl Default for Injector {
    fn default() -> Self {
        Self::new()
    }
}

/// Why injection isn't possible, if it isn't (shown on the other PC).
pub fn injection_problem() -> Option<String> {
    match Injector::new().backend {
        Backend::None(why) => Some(why),
        _ => None,
    }
}

fn open_uinput() -> Result<(Device, Device), String> {
    let mut keys: Vec<u16> = evdev::all().collect();
    keys.sort_unstable();
    keys.dedup();
    let keyboard =
        Device::create("FlowKVM virtual keyboard", &keys, &[], false).map_err(|e| e.to_string())?;
    let pointer = Device::create(
        "FlowKVM virtual pointer",
        &[
            uinput::BTN_LEFT,
            uinput::BTN_RIGHT,
            uinput::BTN_MIDDLE,
            uinput::BTN_SIDE,
            uinput::BTN_EXTRA,
        ],
        &[
            uinput::REL_WHEEL,
            uinput::REL_HWHEEL,
            uinput::REL_WHEEL_HI_RES,
            uinput::REL_HWHEEL_HI_RES,
        ],
        true,
    )
    .map_err(|e| e.to_string())?;
    Ok((keyboard, pointer))
}

impl Injector {
    pub fn new() -> Self {
        let backend = match session() {
            Session::X11 => match X11::connect() {
                Some(x) => Backend::X11(Box::new(x)),
                None => uinput_or_none(),
            },
            _ => uinput_or_none(),
        };
        Self {
            backend,
            pos: (0, 0),
            wheel_acc: [0; 2],
            failures: 0,
        }
    }

    pub fn refresh_desktop(&mut self) {
        if let Backend::Uinput { bounds, .. } = &mut self.backend {
            *bounds = desktop_bounds();
        }
    }

    fn x11_fake(&mut self, ty: u8, detail: u8, x: i16, y: i16) -> bool {
        let Backend::X11(x11) = &self.backend else {
            return false;
        };
        let ok = x11
            .conn
            .xtest_fake_input(ty, detail, 0, x11.root, x, y, 0)
            .is_ok();
        if !ok {
            self.failures += 1;
        }
        ok
    }

    fn move_abs(&mut self, x: i32, y: i32) -> bool {
        self.pos = (x, y);
        match &mut self.backend {
            Backend::X11(_) => self.x11_fake(MOTION_NOTIFY, 0, clamp16(x), clamp16(y)),
            Backend::Uinput {
                pointer, bounds, ..
            } => {
                let (bx, by, bw, bh) = *bounds;
                let nx = ((x - bx) as i64 * uinput::ABS_MAX as i64 / (bw - 1).max(1) as i64)
                    .clamp(0, uinput::ABS_MAX as i64) as i32;
                let ny = ((y - by) as i64 * uinput::ABS_MAX as i64 / (bh - 1).max(1) as i64)
                    .clamp(0, uinput::ABS_MAX as i64) as i32;
                pointer
                    .emit(&[
                        (uinput::EV_ABS, uinput::ABS_X, nx),
                        (uinput::EV_ABS, uinput::ABS_Y, ny),
                    ])
                    .is_ok()
            }
            Backend::None(_) => false,
        }
    }

    fn move_rel(&mut self, dx: i32, dy: i32) -> bool {
        match &self.backend {
            Backend::X11(x11) => {
                // Start from where the pointer really is (the local mouse may have moved it).
                if let Ok(Ok(p)) = x11.conn.query_pointer(x11.root).map(|c| c.reply()) {
                    self.pos = (p.root_x as i32, p.root_y as i32);
                }
                let (x, y) = (self.pos.0 + dx, self.pos.1 + dy);
                self.move_abs(x, y)
            }
            Backend::Uinput { .. } => {
                let (x, y) = (self.pos.0 + dx, self.pos.1 + dy);
                self.move_abs(x, y)
            }
            Backend::None(_) => false,
        }
    }

    fn button(&mut self, b: MouseButton, down: bool) -> bool {
        match &mut self.backend {
            Backend::X11(_) => {
                let n = match b {
                    MouseButton::Left => 1,
                    MouseButton::Middle => 2,
                    MouseButton::Right => 3,
                    MouseButton::X1 => 8,
                    MouseButton::X2 => 9,
                };
                self.x11_fake(if down { BUTTON_PRESS } else { BUTTON_RELEASE }, n, 0, 0)
            }
            Backend::Uinput { pointer, .. } => {
                let code = match b {
                    MouseButton::Left => uinput::BTN_LEFT,
                    MouseButton::Right => uinput::BTN_RIGHT,
                    MouseButton::Middle => uinput::BTN_MIDDLE,
                    MouseButton::X1 => uinput::BTN_SIDE,
                    MouseButton::X2 => uinput::BTN_EXTRA,
                };
                pointer.emit(&[(uinput::EV_KEY, code, down as i32)]).is_ok()
            }
            Backend::None(_) => false,
        }
    }

    fn wheel(&mut self, axis: WheelAxis, delta: i32) -> bool {
        let i = axis as usize;
        self.wheel_acc[i] += delta;
        let notches = self.wheel_acc[i] / 120;
        self.wheel_acc[i] -= notches * 120;
        match &mut self.backend {
            Backend::X11(_) => {
                // Buttons 4/5 scroll up/down, 6/7 left/right. Windows: positive = up/right.
                let button = match (axis, notches > 0) {
                    (WheelAxis::Vertical, true) => 4,
                    (WheelAxis::Vertical, false) => 5,
                    (WheelAxis::Horizontal, true) => 7,
                    (WheelAxis::Horizontal, false) => 6,
                };
                let mut ok = true;
                for _ in 0..notches.unsigned_abs().min(50) {
                    ok &= self.x11_fake(BUTTON_PRESS, button, 0, 0);
                    ok &= self.x11_fake(BUTTON_RELEASE, button, 0, 0);
                }
                ok
            }
            Backend::Uinput { pointer, .. } => {
                // Hi-res axes take the 120-per-notch value directly; the classic axis gets
                // whole notches for older clients.
                let (lo, hi) = match axis {
                    WheelAxis::Vertical => (uinput::REL_WHEEL, uinput::REL_WHEEL_HI_RES),
                    WheelAxis::Horizontal => (uinput::REL_HWHEEL, uinput::REL_HWHEEL_HI_RES),
                };
                let mut evs = vec![(uinput::EV_REL, hi, delta)];
                if notches != 0 {
                    evs.push((uinput::EV_REL, lo, notches));
                }
                pointer.emit(&evs).is_ok()
            }
            Backend::None(_) => false,
        }
    }

    fn key_code(&mut self, code: u16, down: bool) -> bool {
        match &mut self.backend {
            Backend::X11(_) => {
                let keycode = (code + 8).min(255) as u8;
                self.x11_fake(if down { KEY_PRESS } else { KEY_RELEASE }, keycode, 0, 0)
            }
            Backend::Uinput { keyboard, .. } => keyboard
                .emit(&[(uinput::EV_KEY, code, down as i32)])
                .is_ok(),
            Backend::None(_) => false,
        }
    }

    fn key(&mut self, code: KeyCode, up: bool, repeat: bool) -> bool {
        let Some(e) = evdev::from_hid(code) else {
            return true; // a key Linux doesn't have: nothing typed, nothing blocked
        };
        if repeat {
            // evdev repeat value 2 isn't available through XTest; a second press repeats too.
            if let Backend::Uinput { keyboard, .. } = &mut self.backend {
                return keyboard.emit(&[(uinput::EV_KEY, e, 2)]).is_ok();
            }
        }
        self.key_code(e, !up)
    }

    pub fn inject(&mut self, events: &[InputEvent]) -> usize {
        let mut ok = 0;
        for e in events {
            let done = match e {
                InputEvent::Move(m) => match m.mode {
                    MoveMode::Absolute => self.move_abs(m.x, m.y),
                    MoveMode::Relative => self.move_rel(m.x, m.y),
                },
                InputEvent::Button(b) => self.button(b.button, b.down),
                InputEvent::Wheel(w) => self.wheel(w.axis, w.delta),
                InputEvent::Key(k) => self.key(k.code, k.up, k.repeat),
            };
            ok += done as usize;
        }
        if let Backend::X11(x) = &self.backend {
            x.flush();
        }
        ok
    }

    /// Toggle Caps/Num Lock to match `want`. Only possible where the state can be read (X11).
    pub fn sync_locks(&mut self, want: u8) -> u8 {
        let Some(have) = read_lock_state() else {
            return 0;
        };
        let mut toggled = 0;
        for (bit, key) in [(lock::CAPS, KEY_CAPSLOCK), (lock::NUM, KEY_NUMLOCK)] {
            if (have ^ want) & bit != 0 {
                self.key_code(key, true);
                self.key_code(key, false);
                toggled |= bit;
            }
        }
        if let Backend::X11(x) = &self.backend {
            x.flush();
        }
        toggled
    }
}

fn uinput_or_none() -> Backend {
    match open_uinput() {
        Ok((keyboard, pointer)) => Backend::Uinput {
            keyboard,
            pointer,
            bounds: desktop_bounds(),
        },
        Err(e) => Backend::None(format!(
            "Can't create virtual input devices ({e}). Allow access to /dev/uinput (Settings shows how)."
        )),
    }
}

fn clamp16(v: i32) -> i16 {
    v.clamp(i16::MIN as i32, i16::MAX as i32) as i16
}

/// Caps/Num lock from XKB, if an X server is reachable.
fn read_lock_state() -> Option<u8> {
    let x = X11::connect()?;
    x.conn.xkb_use_extension(1, 0).ok()?.reply().ok()?;
    let state = x
        .conn
        .xkb_get_state(x11rb::protocol::xkb::ID::USE_CORE_KBD.into())
        .ok()?
        .reply()
        .ok()?;
    let locked = u16::from(state.locked_mods);
    let mut bits = 0;
    if locked & 0x02 != 0 {
        bits |= lock::CAPS;
    }
    if locked & 0x10 != 0 {
        bits |= lock::NUM;
    }
    Some(bits)
}

/// Lock state to send when this PC takes control: real XKB state on X11, otherwise Num Lock
/// on (the safe default for a keypad).
pub fn lock_state() -> u8 {
    read_lock_state().unwrap_or(lock::NUM)
}

/// FlowKVM may create virtual input devices (needed on Wayland and without X11).
pub fn uinput_writable() -> bool {
    // SAFETY: access() only reads the path.
    unsafe { libc::access(c"/dev/uinput".as_ptr(), libc::W_OK) == 0 }
}
