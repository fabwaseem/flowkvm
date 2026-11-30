use crate::keys::KeyCode;
use serde::{Deserialize, Serialize};

/// Standard mouse buttons. Wire values are stable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum MouseButton {
    Left = 1,
    Right = 2,
    Middle = 3,
    X1 = 4,
    X2 = 5,
}

impl MouseButton {
    pub const ALL: [MouseButton; 5] = [
        MouseButton::Left,
        MouseButton::Right,
        MouseButton::Middle,
        MouseButton::X1,
        MouseButton::X2,
    ];
    pub fn from_u8(v: u8) -> Option<Self> {
        Self::ALL.get((v as usize).wrapping_sub(1)).copied()
    }
    /// Bit in a button mask.
    pub fn bit(self) -> u8 {
        1 << (self as u8 - 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum WheelAxis {
    Vertical = 0,
    Horizontal = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
#[repr(u8)]
pub enum MoveMode {
    /// Absolute position in the receiver's own desktop coordinates (Windows: pixels; macOS:
    /// points; each side reports its monitors in the units it injects in).
    #[default]
    Absolute = 0,
    /// Relative delta in the receiver's units.
    Relative = 1,
}

/// A keyboard transition of one physical key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyEvent {
    pub code: KeyCode,
    pub up: bool,
    /// An auto-repeat of a key that is already down (the sender's keyboard repeat). Receivers
    /// that don't repeat injected keys themselves (macOS) mark the event as a repeat.
    pub repeat: bool,
}

impl KeyEvent {
    pub fn down(code: KeyCode) -> Self {
        Self {
            code,
            up: false,
            repeat: false,
        }
    }
    pub fn release(code: KeyCode) -> Self {
        Self {
            code,
            up: true,
            repeat: false,
        }
    }
    /// Bitset slot of the key; `None` for codes this protocol can't track.
    pub fn slot(&self) -> Option<u16> {
        self.code.slot()
    }
}

/// A key event as protocol 1 carried it (Windows virtual key + scan code). Only used to talk
/// to peers older than 0.4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LegacyKey {
    pub vk: u16,
    pub scan: u16,
    pub up: bool,
    pub extended: bool,
}

impl LegacyKey {
    pub fn to_key(self) -> Option<KeyEvent> {
        crate::keys::windows::to_hid(self.vk, self.scan, self.extended).map(|code| KeyEvent {
            code,
            up: self.up,
            repeat: false,
        })
    }
    pub fn from_key(k: &KeyEvent) -> Option<Self> {
        crate::keys::windows::from_hid(k.code).map(|w| LegacyKey {
            vk: w.vk,
            scan: w.scan,
            up: k.up,
            extended: w.extended,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseMove {
    pub mode: MoveMode,
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseButtonEvent {
    pub button: MouseButton,
    pub down: bool,
}

/// Wheel movement: 120 = one notch (Windows `WHEEL_DELTA`, Linux `v120`); smaller values are
/// high-resolution steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseWheel {
    pub axis: WheelAxis,
    pub delta: i32,
    /// From a touchpad or other continuous device rather than a notched wheel. macOS receivers
    /// scroll by pixels for continuous input and by lines for wheels.
    pub continuous: bool,
}

/// Any injectable input event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEvent {
    Move(MouseMove),
    Button(MouseButtonEvent),
    Wheel(MouseWheel),
    Key(KeyEvent),
}

impl InputEvent {
    /// Events whose loss would leave state inconsistent (presses/releases).
    pub fn is_critical(&self) -> bool {
        matches!(self, InputEvent::Button(_) | InputEvent::Key(_))
    }
}
