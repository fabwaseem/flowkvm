//! Game controllers on macOS.
//!
//! - Sharing: controllers connected to this Mac (Xbox, PlayStation, MFi…) are read through
//!   Apple's GameController framework and reported in XInput terms.
//! - Playing: not possible (macOS can't add virtual controllers).

use flowkvm_protocol::GamepadState;
use objc2_game_controller::{
    GCController, GCControllerButtonInput, GCControllerDirectionPad, GCExtendedGamepad,
};
use std::sync::Once;

static BACKGROUND: Once = Once::new();

/// Stick value (-1…1) in XInput units.
fn axis(v: f32) -> i16 {
    (v.clamp(-1.0, 1.0) * 32767.0) as i16
}

/// Every connected controller (up to four).
pub fn read_gamepads() -> Vec<GamepadState> {
    // SAFETY: plain class calls of the GameController framework; the objects returned are
    // retained and only read.
    unsafe {
        // Keep reading controllers while FlowKVM isn't the app in front (it rarely is).
        // (macOS 11.3 and later.)
        BACKGROUND.call_once(|| {
            use objc2::{sel, ClassType};
            if GCController::class()
                .metaclass()
                .responds_to(sel!(setShouldMonitorBackgroundEvents:))
            {
                GCController::setShouldMonitorBackgroundEvents(true);
            }
        });
        GCController::controllers()
            .iter()
            .filter_map(|c| c.extendedGamepad())
            .take(4)
            .enumerate()
            .map(|(i, g)| state(i as u8, &g))
            .collect()
    }
}

/// One controller in XInput terms.
///
/// # Safety
/// `g` must be a live controller profile (reads only).
unsafe fn state(index: u8, g: &GCExtendedGamepad) -> GamepadState {
    let pressed = |b: &GCControllerButtonInput| b.isPressed();
    let trigger = |b: &GCControllerButtonInput| (b.value().clamp(0.0, 1.0) * 255.0) as u8;
    let stick = |d: &GCControllerDirectionPad| (axis(d.xAxis().value()), axis(d.yAxis().value()));
    let mut buttons = 0u16;
    let mut set = |bit: u16, on: bool| {
        if on {
            buttons |= bit;
        }
    };
    let dpad = g.dpad();
    set(0x0001, pressed(&dpad.up()));
    set(0x0002, pressed(&dpad.down()));
    set(0x0004, pressed(&dpad.left()));
    set(0x0008, pressed(&dpad.right()));
    set(0x0010, pressed(&g.buttonMenu()));
    set(0x0020, g.buttonOptions().is_some_and(|b| pressed(&b)));
    set(
        0x0040,
        g.leftThumbstickButton().is_some_and(|b| pressed(&b)),
    );
    set(
        0x0080,
        g.rightThumbstickButton().is_some_and(|b| pressed(&b)),
    );
    set(0x0100, pressed(&g.leftShoulder()));
    set(0x0200, pressed(&g.rightShoulder()));
    set(0x0400, g.buttonHome().is_some_and(|b| pressed(&b)));
    set(0x1000, pressed(&g.buttonA()));
    set(0x2000, pressed(&g.buttonB()));
    set(0x4000, pressed(&g.buttonX()));
    set(0x8000, pressed(&g.buttonY()));
    let (lx, ly) = stick(&g.leftThumbstick());
    let (rx, ry) = stick(&g.rightThumbstick());
    GamepadState {
        index,
        buttons,
        left_trigger: trigger(&g.leftTrigger()),
        right_trigger: trigger(&g.rightTrigger()),
        lx,
        ly, // up is positive in both
        rx,
        ry,
    }
}

#[derive(Default)]
pub struct VirtualPads;

impl VirtualPads {
    pub fn new() -> Self {
        Self
    }
    pub fn update(&self, _s: GamepadState) {}
    pub fn reset(&self) {}
}

pub fn virtual_pads_available() -> bool {
    false
}

/// A Mac can't play controllers from other PCs (no virtual controller support in macOS).
pub fn install_virtual_pad_driver() -> Result<(), String> {
    Err("A Mac can't play controllers from other PCs: macOS has no way to add virtual controllers. Controllers connected to this Mac can still be used on other PCs.".into())
}
