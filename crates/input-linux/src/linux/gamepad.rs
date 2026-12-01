//! Game controllers on Linux.
//!
//! - Sharing: controllers plugged into this PC are read through the joystick devices
//!   (`/dev/input/js*`, readable by the person at the screen on every mainstream desktop) and
//!   reported in XInput terms. Buttons and sticks follow the Xbox layout the kernel gives
//!   Xbox, PlayStation and most other pads.
//! - Playing: input from another PC goes to virtual Xbox 360 style controllers made with
//!   uinput (needs write access to `/dev/uinput`; Settings can grant it).

use super::uinput::{Device, EV_ABS, EV_KEY};
use flowkvm_protocol::GamepadState;
use std::io::Read;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// Controllers being read, by slot (js0-js3).
static PADS: OnceLock<Mutex<[Option<GamepadState>; 4]>> = OnceLock::new();

fn pads() -> &'static Mutex<[Option<GamepadState>; 4]> {
    PADS.get_or_init(|| {
        // One thread looks for controllers; each found one is read on its own thread.
        let _ = std::thread::Builder::new()
            .name("flowkvm-gamepad-scan".into())
            .spawn(|| {
                let mut reading = [false; 4];
                loop {
                    for (i, on) in reading.iter_mut().enumerate() {
                        let path = format!("/dev/input/js{i}");
                        let reader_alive = PADS
                            .get()
                            .and_then(|p| p.lock().ok().map(|p| p[i].is_some()))
                            .unwrap_or(false);
                        if *on && reader_alive {
                            continue;
                        }
                        if let Some(f) = std::fs::File::open(&path).ok().filter(is_gamepad) {
                            *on = true;
                            let _ = std::thread::Builder::new()
                                .name(format!("flowkvm-js{i}"))
                                .spawn(move || read_device(i, f));
                        } else {
                            *on = false;
                        }
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
            });
        Mutex::new([None; 4])
    })
}

/// Whether a joystick device is a game controller (not a laptop's motion sensor, which shows
/// up as a joystick too): it has several buttons and a name that isn't a sensor's.
fn is_gamepad(f: &std::fs::File) -> bool {
    use std::os::fd::AsRawFd;
    const JSIOCGBUTTONS: libc::c_ulong = 0x8001_6a12;
    const JSIOCGNAME_128: libc::c_ulong = 0x8080_6a13;
    let mut buttons: u8 = 0;
    let mut name = [0u8; 128];
    // SAFETY: both ioctls write into the buffers given, of the sizes encoded in the requests.
    let ok = unsafe {
        libc::ioctl(f.as_raw_fd(), JSIOCGBUTTONS as _, &mut buttons) >= 0
            && libc::ioctl(f.as_raw_fd(), JSIOCGNAME_128 as _, name.as_mut_ptr()) >= 0
    };
    let name = String::from_utf8_lossy(&name)
        .trim_end_matches('\0')
        .to_lowercase();
    ok && buttons >= 4
        && !["accelerometer", "motion sensors", "touchpad", "trackpoint"]
            .iter()
            .any(|w| name.contains(w))
}

/// Read one joystick device until it is unplugged.
fn read_device(slot: usize, mut f: std::fs::File) {
    let mut st = GamepadState::neutral(slot as u8);
    if let Ok(mut p) = pads().lock() {
        p[slot] = Some(st);
    }
    let mut ev = [0u8; 8];
    while f.read_exact(&mut ev).is_ok() {
        let value = i16::from_le_bytes([ev[4], ev[5]]);
        let kind = ev[6] & !0x80; // 0x80: initial state
        apply(&mut st, kind, ev[7], value);
        if let Ok(mut p) = pads().lock() {
            p[slot] = Some(st);
        }
    }
    if let Ok(mut p) = pads().lock() {
        p[slot] = None;
    }
}

/// Joystick button number (Xbox layout) → XInput bit.
const JS_BUTTONS: [u16; 11] = [
    0x1000, // A
    0x2000, // B
    0x4000, // X
    0x8000, // Y
    0x0100, // LB
    0x0200, // RB
    0x0020, // Back
    0x0010, // Start
    0x0400, // Guide
    0x0040, // Left stick
    0x0080, // Right stick
];

/// One joystick event applied to a state (`kind` 1: button, 2: axis).
fn apply(st: &mut GamepadState, kind: u8, number: u8, value: i16) {
    let trigger = |v: i16| ((v as i32 + 32767) * 255 / 65534).clamp(0, 255) as u8;
    let flip = |v: i16| (-(v as i32)).clamp(-32768, 32767) as i16;
    let set = |st: &mut GamepadState, bit: u16, on: bool| {
        if on {
            st.buttons |= bit;
        } else {
            st.buttons &= !bit;
        }
    };
    match (kind, number) {
        (1, n) => {
            if let Some(&bit) = JS_BUTTONS.get(n as usize) {
                set(st, bit, value != 0);
            }
        }
        (2, 0) => st.lx = value,
        (2, 1) => st.ly = flip(value), // down is positive here, up in XInput
        (2, 2) => st.left_trigger = trigger(value),
        (2, 3) => st.rx = value,
        (2, 4) => st.ry = flip(value),
        (2, 5) => st.right_trigger = trigger(value),
        (2, 6) => {
            set(st, 0x0004, value < 0); // left
            set(st, 0x0008, value > 0); // right
        }
        (2, 7) => {
            set(st, 0x0001, value < 0); // up
            set(st, 0x0002, value > 0); // down
        }
        _ => {}
    }
}

/// Every connected controller (up to four).
pub fn read_gamepads() -> Vec<GamepadState> {
    pads()
        .lock()
        .map(|p| p.iter().flatten().copied().collect())
        .unwrap_or_default()
}

/// XInput button bit → Linux button code.
const BUTTONS: [(u16, u16); 11] = [
    (0x1000, 0x130), // A → BTN_SOUTH
    (0x2000, 0x131), // B → BTN_EAST
    (0x4000, 0x133), // X → BTN_NORTH
    (0x8000, 0x134), // Y → BTN_WEST
    (0x0100, 0x136), // LB → BTN_TL
    (0x0200, 0x137), // RB → BTN_TR
    (0x0020, 0x13A), // Back → BTN_SELECT
    (0x0010, 0x13B), // Start → BTN_START
    (0x0400, 0x13C), // Guide → BTN_MODE
    (0x0040, 0x13D), // Left stick → BTN_THUMBL
    (0x0080, 0x13E), // Right stick → BTN_THUMBR
];
const ABS_X: u16 = 0;
const ABS_Y: u16 = 1;
const ABS_Z: u16 = 2;
const ABS_RX: u16 = 3;
const ABS_RY: u16 = 4;
const ABS_RZ: u16 = 5;
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT0Y: u16 = 0x11;

/// Linux events for a controller state.
pub fn gamepad_events(s: &GamepadState) -> Vec<(u16, u16, i32)> {
    let mut ev: Vec<(u16, u16, i32)> = BUTTONS
        .iter()
        .map(|&(bit, code)| (EV_KEY, code, (s.buttons & bit != 0) as i32))
        .collect();
    let dpad = |neg: u16, pos: u16| -> i32 {
        (s.buttons & pos != 0) as i32 - (s.buttons & neg != 0) as i32
    };
    ev.extend([
        (EV_ABS, ABS_X, s.lx as i32),
        // XInput's up is positive; Linux's is negative.
        (EV_ABS, ABS_Y, -(s.ly as i32) - 1),
        (EV_ABS, ABS_RX, s.rx as i32),
        (EV_ABS, ABS_RY, -(s.ry as i32) - 1),
        (EV_ABS, ABS_Z, s.left_trigger as i32),
        (EV_ABS, ABS_RZ, s.right_trigger as i32),
        (EV_ABS, ABS_HAT0X, dpad(0x0004, 0x0008)),
        (EV_ABS, ABS_HAT0Y, dpad(0x0001, 0x0002)),
    ]);
    ev
}

/// Virtual controllers (one per slot, made when first used).
#[derive(Default)]
pub struct VirtualPads {
    pads: Mutex<[Option<Device>; 4]>,
}

impl VirtualPads {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(&self, s: GamepadState) {
        let Ok(mut pads) = self.pads.lock() else {
            return;
        };
        let slot = &mut pads[(s.index as usize).min(3)];
        if slot.is_none() {
            let buttons: Vec<u16> = BUTTONS.iter().map(|b| b.1).collect();
            let axes = [
                (ABS_X, -32768, 32767),
                (ABS_Y, -32768, 32767),
                (ABS_RX, -32768, 32767),
                (ABS_RY, -32768, 32767),
                (ABS_Z, 0, 255),
                (ABS_RZ, 0, 255),
                (ABS_HAT0X, -1, 1),
                (ABS_HAT0Y, -1, 1),
            ];
            *slot = Device::create_gamepad("FlowKVM controller", &buttons, &axes).ok();
        }
        if let Some(d) = slot.as_mut() {
            let _ = d.emit(&gamepad_events(&s));
        }
    }

    pub fn reset(&self) {
        if let Ok(mut pads) = self.pads.lock() {
            *pads = Default::default();
        }
    }
}

/// Whether virtual controllers can be made (write access to /dev/uinput).
pub fn virtual_pads_available() -> bool {
    std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/uinput")
        .is_ok()
}

/// Let this PC play controllers from other PCs: give the person at the screen access to
/// `/dev/uinput` (a udev rule, and the module loaded at start). Asks for the admin password.
pub fn install_virtual_pad_driver() -> Result<(), String> {
    const SCRIPT: &str = "set -e; modprobe uinput || true;         printf '%s\n' 'KERNEL==\"uinput\", SUBSYSTEM==\"misc\", TAG+=\"uaccess\", OPTIONS+=\"static_node=uinput\"'           > /etc/udev/rules.d/60-flowkvm-uinput.rules;         echo uinput > /etc/modules-load.d/flowkvm-uinput.conf;         udevadm control --reload-rules; udevadm trigger --name-match=uinput || true";
    let status = std::process::Command::new("pkexec")
        .args(["sh", "-c", SCRIPT])
        .status()
        .map_err(|e| format!("Couldn't ask for permission (pkexec): {e}"))?;
    match status.code() {
        Some(0) => {
            std::thread::sleep(Duration::from_millis(500));
            if virtual_pads_available() {
                Ok(())
            } else {
                Err(
                    "Access was set up. Sign out and in again if controllers don't work yet."
                        .into(),
                )
            }
        }
        Some(126) | Some(127) => Err("The permission request was cancelled.".into()),
        _ => Err("Setting up controller access didn't work.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joystick_events_map_to_xinput() {
        let mut s = GamepadState::neutral(0);
        apply(&mut s, 1, 0, 1); // A down
        apply(&mut s, 2, 1, -32767); // left stick up
        apply(&mut s, 2, 5, 32767); // right trigger full
        apply(&mut s, 2, 7, -32767); // d-pad up
        assert_eq!(s.buttons & 0x1000, 0x1000);
        assert_eq!(s.buttons & 0x0001, 0x0001);
        assert_eq!(s.ly, 32767);
        assert_eq!(s.right_trigger, 255);
        apply(&mut s, 1, 0, 0);
        apply(&mut s, 2, 7, 0);
        assert_eq!(s.buttons, 0);
    }

    #[test]
    fn xinput_state_maps_to_linux_events() {
        let s = GamepadState {
            index: 0,
            buttons: 0x1000 | 0x0001,
            left_trigger: 200,
            ly: 32767,
            ..Default::default()
        };
        let ev = gamepad_events(&s);
        assert!(ev.contains(&(EV_KEY, 0x130, 1)));
        assert!(ev.contains(&(EV_KEY, 0x131, 0)));
        assert!(ev.contains(&(EV_ABS, ABS_Y, -32768)));
        assert!(ev.contains(&(EV_ABS, ABS_Z, 200)));
        assert!(ev.contains(&(EV_ABS, ABS_HAT0Y, -1)));
    }
}
