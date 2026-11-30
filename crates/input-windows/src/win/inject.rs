//! Input injection with `SendInput`.

use crate::{virtual_desktop, FLOWKVM_EXTRA_INFO};
use flowkvm_protocol::keys::{lock, windows::from_hid};
use flowkvm_protocol::{InputEvent, MouseButton, MoveMode, WheelAxis};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE,
    MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEEVENTF_XDOWN,
    MOUSEEVENTF_XUP, MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY,
};

/// Converts protocol events into `INPUT` records and sends them.
pub struct Injector {
    vd: (i32, i32, i32, i32),
    pub failures: u64,
}

impl Default for Injector {
    fn default() -> Self {
        Self::new()
    }
}

impl Injector {
    pub fn new() -> Self {
        Self {
            vd: virtual_desktop(),
            failures: 0,
        }
    }

    /// Re-read the virtual desktop bounds (after a display change).
    pub fn refresh_desktop(&mut self) {
        self.vd = virtual_desktop();
    }

    /// Normalise a virtual-desktop pixel to the 0..=65535 absolute range, targeting the pixel
    /// centre so Windows' floor() mapping lands exactly on (x, y).
    fn normalize(&self, x: i32, y: i32) -> (i32, i32) {
        let (vx, vy, vw, vh) = self.vd;
        let nx = (((x - vx) as i64 * 65536 + 32768) / vw.max(1) as i64).clamp(0, 65535);
        let ny = (((y - vy) as i64 * 65536 + 32768) / vh.max(1) as i64).clamp(0, 65535);
        (nx as i32, ny as i32)
    }

    fn mouse(dx: i32, dy: i32, data: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: data as _,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: FLOWKVM_EXTRA_INFO,
                },
            },
        }
    }

    fn key(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: FLOWKVM_EXTRA_INFO,
                },
            },
        }
    }

    /// The `INPUT` for an event, or `None` for a key Windows can't type (a code from another
    /// OS with no Windows equivalent).
    pub fn to_input(&self, ev: &InputEvent) -> Option<INPUT> {
        Some(match ev {
            InputEvent::Move(m) => match m.mode {
                MoveMode::Absolute => {
                    let (nx, ny) = self.normalize(m.x, m.y);
                    Self::mouse(
                        nx,
                        ny,
                        0,
                        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                    )
                }
                MoveMode::Relative => Self::mouse(m.x, m.y, 0, MOUSEEVENTF_MOVE),
            },
            InputEvent::Button(b) => {
                let (flags, data) = match (b.button, b.down) {
                    (MouseButton::Left, true) => (MOUSEEVENTF_LEFTDOWN, 0),
                    (MouseButton::Left, false) => (MOUSEEVENTF_LEFTUP, 0),
                    (MouseButton::Right, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
                    (MouseButton::Right, false) => (MOUSEEVENTF_RIGHTUP, 0),
                    (MouseButton::Middle, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
                    (MouseButton::Middle, false) => (MOUSEEVENTF_MIDDLEUP, 0),
                    (MouseButton::X1, true) => (MOUSEEVENTF_XDOWN, 1),
                    (MouseButton::X1, false) => (MOUSEEVENTF_XUP, 1),
                    (MouseButton::X2, true) => (MOUSEEVENTF_XDOWN, 2),
                    (MouseButton::X2, false) => (MOUSEEVENTF_XUP, 2),
                };
                Self::mouse(0, 0, data, flags)
            }
            InputEvent::Wheel(w) => {
                let flags = match w.axis {
                    WheelAxis::Vertical => MOUSEEVENTF_WHEEL,
                    WheelAxis::Horizontal => MOUSEEVENTF_HWHEEL,
                };
                Self::mouse(0, 0, w.delta, flags)
            }
            InputEvent::Key(k) => {
                let w = from_hid(k.code)?;
                let mut flags = KEYBD_EVENT_FLAGS(0);
                if k.up {
                    flags |= KEYEVENTF_KEYUP;
                }
                if w.extended {
                    flags |= KEYEVENTF_EXTENDEDKEY;
                }
                if w.scan != 0 {
                    // Scan-code injection: the receiver's keyboard layout decides the character,
                    // exactly like a physical keyboard plugged into it.
                    Self::key(0, w.scan, flags | KEYEVENTF_SCANCODE)
                } else {
                    Self::key(w.vk, 0, flags)
                }
            }
        })
    }

    /// Press and release lock keys until Caps/Num/Scroll lock match `want`
    /// ([`lock`] bits). Returns the bits that were toggled.
    pub fn sync_locks(&mut self, want: u8) -> u8 {
        let toggle = lock_state() ^ want;
        let mut inputs = Vec::new();
        for (bit, vk) in [
            (lock::CAPS, 0x14u16),
            (lock::NUM, 0x90),
            (lock::SCROLL, 0x91),
        ] {
            if toggle & bit != 0 {
                inputs.push(Self::key(vk, 0, KEYBD_EVENT_FLAGS(0)));
                inputs.push(Self::key(vk, 0, KEYEVENTF_KEYUP));
            }
        }
        if !inputs.is_empty() {
            // SAFETY: inputs is a valid slice of INPUT structures.
            unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        }
        toggle
    }

    /// Inject a batch atomically (SendInput guarantees no interleaving with other input).
    /// Returns the number of events Windows accepted. Fewer than requested means the input
    /// was blocked (UIPI: target window is elevated; or the secure desktop is active).
    pub fn inject(&mut self, events: &[InputEvent]) -> usize {
        if events.is_empty() {
            return 0;
        }
        let mut stack: [INPUT; 16] = unsafe { std::mem::zeroed() };
        let mut heap: Vec<INPUT> = Vec::new();
        let mut count = 0;
        for e in events {
            if let Some(input) = self.to_input(e) {
                if count < stack.len() && heap.is_empty() {
                    stack[count] = input;
                } else {
                    if heap.is_empty() {
                        heap.extend_from_slice(&stack[..count]);
                    }
                    heap.push(input);
                }
                count += 1;
            }
        }
        let skipped = events.len() - count;
        if count == 0 {
            return skipped;
        }
        let inputs: &[INPUT] = if heap.is_empty() {
            &stack[..count]
        } else {
            &heap
        };
        // SAFETY: inputs is a valid slice of INPUT structures.
        let n = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) } as usize;
        if n < count {
            self.failures += 1;
        }
        // Keys Windows can't type count as handled: nothing was blocked.
        n + skipped
    }
}

/// Current Caps/Num/Scroll lock state ([`lock`] bits).
pub fn lock_state() -> u8 {
    let mut bits = 0;
    for (bit, vk) in [(lock::CAPS, 0x14), (lock::NUM, 0x90), (lock::SCROLL, 0x91)] {
        // SAFETY: plain Win32 call. The low bit is the toggle state.
        if unsafe { GetKeyState(vk) } & 1 != 0 {
            bits |= bit;
        }
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization_maps_corners() {
        let inj = Injector {
            vd: (-1920, 0, 1920 + 2560, 1440),
            failures: 0,
        };
        assert_eq!(inj.normalize(-1920, 0), (7, 22));
        let (nx, ny) = inj.normalize(2559, 1439);
        assert!(nx <= 65535 && ny <= 65535);
        // Round trip using Windows' mapping: pixel = floor(n * w / 65536) + origin
        for x in [-1920, -1, 0, 1, 1234, 2559] {
            let (nx, _) = inj.normalize(x, 0);
            let back = (nx as i64 * 4480 / 65536) as i32 - 1920;
            assert_eq!(back, x, "x={x}");
        }
    }
}
