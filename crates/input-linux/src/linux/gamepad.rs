//! Game controllers on Linux: input from another PC is played through virtual Xbox 360 style
//! controllers made with uinput. Reading local controllers to share them isn't done on Linux.

use super::uinput::{Device, EV_ABS, EV_KEY};
use flowkvm_protocol::GamepadState;
use std::sync::Mutex;

/// Controllers aren't read on Linux yet.
pub fn read_gamepads() -> Vec<GamepadState> {
    Vec::new()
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

#[cfg(test)]
mod tests {
    use super::*;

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
