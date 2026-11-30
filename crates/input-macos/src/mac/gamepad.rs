//! Game controllers: not shared on macOS yet (macOS has no virtual controller driver).

use flowkvm_protocol::GamepadState;

pub fn read_gamepads() -> Vec<GamepadState> {
    Vec::new()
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
