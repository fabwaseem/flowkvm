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
    /// Absolute position in the receiver's virtual-desktop pixels.
    #[default]
    Absolute = 0,
    /// Relative delta in pixels.
    Relative = 1,
}

/// A keyboard transition. `scan` is the hardware scan code (0 if the key has none),
/// `extended` is the E0 prefix flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyEvent {
    pub vk: u16,
    pub scan: u16,
    pub up: bool,
    pub extended: bool,
}

/// Identity of a physical key for state tracking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum KeySlot {
    /// `scan | extended << 8`, range 0..512.
    Scan(u16),
    /// Virtual-key fallback for keys without a scan code.
    Vk(u8),
}

impl KeyEvent {
    pub fn slot(&self) -> KeySlot {
        if self.scan != 0 && self.scan < 0x100 {
            KeySlot::Scan(self.scan | ((self.extended as u16) << 8))
        } else {
            KeySlot::Vk((self.vk & 0xff) as u8)
        }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseWheel {
    pub axis: WheelAxis,
    pub delta: i32,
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
