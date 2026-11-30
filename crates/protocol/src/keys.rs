//! Platform-neutral key identity.
//!
//! Keys travel as **USB HID usages**: the physical key, not the character it produces. The
//! receiving PC's own keyboard layout turns it into a character, exactly as if the keyboard
//! were plugged into it. Each platform converts its native codes with one table; this module
//! holds the Windows table (also used to talk to peers on protocol 1, which sent Windows codes).
//!
//! Every [`KeyCode`] has a compact [`KeyCode::slot`] (0..[`KEY_SLOTS`]) used for pressed-key
//! bitsets and ownership tracking. Codes without a slot are not representable and are dropped.

/// HID usage page: keyboard/keypad.
pub const PAGE_KEYBOARD: u16 = 0x07;
/// HID usage page: consumer (media and browser keys).
pub const PAGE_CONSUMER: u16 = 0x0C;
/// HID usage page: generic desktop (system sleep/wake).
pub const PAGE_DESKTOP: u16 = 0x01;
/// Vendor page carrying a Windows virtual-key code for keys with no HID equivalent. Only a
/// Windows receiver can type them; others ignore them (but still track and release them).
pub const PAGE_WINDOWS_VK: u16 = 0xFF00;

/// Number of distinct key slots (bitset size).
pub const KEY_SLOTS: usize = 576;
/// Bytes in a key bitset.
pub const KEY_BITSET_BYTES: usize = KEY_SLOTS / 8;

const SLOT_SPECIAL: usize = 256;
const SLOT_VK: usize = 320;

/// Keys outside the keyboard page that have a slot, in slot order (max 64).
const SPECIAL: &[(u16, u16)] = &[
    (PAGE_CONSUMER, 0xE2),  // Mute
    (PAGE_CONSUMER, 0xEA),  // Volume down
    (PAGE_CONSUMER, 0xE9),  // Volume up
    (PAGE_CONSUMER, 0xB5),  // Next track
    (PAGE_CONSUMER, 0xB6),  // Previous track
    (PAGE_CONSUMER, 0xB7),  // Stop
    (PAGE_CONSUMER, 0xCD),  // Play/pause
    (PAGE_CONSUMER, 0x18A), // Mail
    (PAGE_CONSUMER, 0x183), // Media select
    (PAGE_CONSUMER, 0x194), // My computer / file browser
    (PAGE_CONSUMER, 0x192), // Calculator
    (PAGE_CONSUMER, 0x224), // Browser back
    (PAGE_CONSUMER, 0x225), // Browser forward
    (PAGE_CONSUMER, 0x227), // Browser refresh
    (PAGE_CONSUMER, 0x226), // Browser stop
    (PAGE_CONSUMER, 0x221), // Browser search
    (PAGE_CONSUMER, 0x22A), // Browser favorites
    (PAGE_CONSUMER, 0x223), // Browser home
    (PAGE_CONSUMER, 0x6F),  // Brightness up
    (PAGE_CONSUMER, 0x70),  // Brightness down
    (PAGE_DESKTOP, 0x82),   // System sleep
    (PAGE_DESKTOP, 0x83),   // System wake
];

/// A physical key: HID usage page + usage id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyCode {
    pub page: u16,
    pub usage: u16,
}

impl KeyCode {
    pub const fn kb(usage: u16) -> Self {
        Self {
            page: PAGE_KEYBOARD,
            usage,
        }
    }
    pub const fn new(page: u16, usage: u16) -> Self {
        Self { page, usage }
    }

    /// Compact index for bitsets, or `None` if this code is not supported.
    pub fn slot(self) -> Option<u16> {
        match self.page {
            PAGE_KEYBOARD if self.usage < 256 && self.usage >= 4 => Some(self.usage),
            PAGE_WINDOWS_VK if self.usage > 0 && self.usage < 256 => {
                Some((SLOT_VK + self.usage as usize) as u16)
            }
            _ => SPECIAL
                .iter()
                .position(|&(p, u)| p == self.page && u == self.usage)
                .map(|i| (SLOT_SPECIAL + i) as u16),
        }
    }

    /// Inverse of [`KeyCode::slot`].
    pub fn from_slot(slot: u16) -> Option<Self> {
        let s = slot as usize;
        match s {
            4..=255 => Some(Self::kb(slot)),
            SLOT_SPECIAL..=319 => SPECIAL.get(s - SLOT_SPECIAL).map(|&(p, u)| Self::new(p, u)),
            321..=575 => Some(Self::new(PAGE_WINDOWS_VK, (s - SLOT_VK) as u16)),
            _ => None,
        }
    }

    pub fn is_modifier(self) -> bool {
        self.page == PAGE_KEYBOARD && (0xE0..=0xE7).contains(&self.usage)
    }
}

/// Well-known keyboard-page usages.
pub mod hid {
    use super::KeyCode;
    pub const A: KeyCode = KeyCode::kb(0x04);
    pub const Z: KeyCode = KeyCode::kb(0x1D);
    pub const ENTER: KeyCode = KeyCode::kb(0x28);
    pub const ESCAPE: KeyCode = KeyCode::kb(0x29);
    pub const BACKSPACE: KeyCode = KeyCode::kb(0x2A);
    pub const TAB: KeyCode = KeyCode::kb(0x2B);
    pub const SPACE: KeyCode = KeyCode::kb(0x2C);
    pub const CAPS_LOCK: KeyCode = KeyCode::kb(0x39);
    pub const F1: KeyCode = KeyCode::kb(0x3A);
    pub const F12: KeyCode = KeyCode::kb(0x45);
    pub const PRINT_SCREEN: KeyCode = KeyCode::kb(0x46);
    pub const SCROLL_LOCK: KeyCode = KeyCode::kb(0x47);
    pub const PAUSE: KeyCode = KeyCode::kb(0x48);
    pub const INSERT: KeyCode = KeyCode::kb(0x49);
    pub const HOME: KeyCode = KeyCode::kb(0x4A);
    pub const PAGE_UP: KeyCode = KeyCode::kb(0x4B);
    pub const DELETE: KeyCode = KeyCode::kb(0x4C);
    pub const END: KeyCode = KeyCode::kb(0x4D);
    pub const PAGE_DOWN: KeyCode = KeyCode::kb(0x4E);
    pub const RIGHT: KeyCode = KeyCode::kb(0x4F);
    pub const LEFT: KeyCode = KeyCode::kb(0x50);
    pub const DOWN: KeyCode = KeyCode::kb(0x51);
    pub const UP: KeyCode = KeyCode::kb(0x52);
    pub const NUM_LOCK: KeyCode = KeyCode::kb(0x53);
    pub const F13: KeyCode = KeyCode::kb(0x68);
    pub const LEFT_CTRL: KeyCode = KeyCode::kb(0xE0);
    pub const LEFT_SHIFT: KeyCode = KeyCode::kb(0xE1);
    pub const LEFT_ALT: KeyCode = KeyCode::kb(0xE2);
    pub const LEFT_META: KeyCode = KeyCode::kb(0xE3);
    pub const RIGHT_CTRL: KeyCode = KeyCode::kb(0xE4);
    pub const RIGHT_SHIFT: KeyCode = KeyCode::kb(0xE5);
    pub const RIGHT_ALT: KeyCode = KeyCode::kb(0xE6);
    pub const RIGHT_META: KeyCode = KeyCode::kb(0xE7);

    /// Letter key `A`..`Z` from an ASCII letter.
    pub fn letter(c: u8) -> Option<KeyCode> {
        let c = c.to_ascii_uppercase();
        c.is_ascii_uppercase()
            .then(|| KeyCode::kb(0x04 + (c - b'A') as u16))
    }
    /// Digit key `0`..`9` (top row).
    pub fn digit(c: u8) -> Option<KeyCode> {
        match c {
            b'1'..=b'9' => Some(KeyCode::kb(0x1E + (c - b'1') as u16)),
            b'0' => Some(KeyCode::kb(0x27)),
            _ => None,
        }
    }
    /// Number pad digit 1..9.
    pub fn keypad_digit(d: u8) -> Option<KeyCode> {
        (1..=9)
            .contains(&d)
            .then(|| KeyCode::kb(0x59 + (d - 1) as u16))
    }
    /// Function key F1..F24.
    pub fn function(n: u16) -> Option<KeyCode> {
        match n {
            1..=12 => Some(KeyCode::kb(0x3A + n - 1)),
            13..=24 => Some(KeyCode::kb(0x68 + n - 13)),
            _ => None,
        }
    }
}

/// Lock-key state bits (LockState message).
pub mod lock {
    pub const CAPS: u8 = 1;
    pub const NUM: u8 = 2;
    pub const SCROLL: u8 = 4;
}

/// Windows virtual-key and scan-code conversion.
pub mod windows {
    use super::*;

    /// A key as Windows identifies it. `scan` is set-1 make code (no E0 prefix); `extended`
    /// is the E0 prefix.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct WinKey {
        pub vk: u16,
        pub scan: u16,
        pub extended: bool,
    }

    /// (HID keyboard usage, scan, extended).
    const SCAN: &[(u16, u16, bool)] = &[
        (0x04, 0x1E, false), // A
        (0x05, 0x30, false), // B
        (0x06, 0x2E, false), // C
        (0x07, 0x20, false), // D
        (0x08, 0x12, false), // E
        (0x09, 0x21, false), // F
        (0x0A, 0x22, false), // G
        (0x0B, 0x23, false), // H
        (0x0C, 0x17, false), // I
        (0x0D, 0x24, false), // J
        (0x0E, 0x25, false), // K
        (0x0F, 0x26, false), // L
        (0x10, 0x32, false), // M
        (0x11, 0x31, false), // N
        (0x12, 0x18, false), // O
        (0x13, 0x19, false), // P
        (0x14, 0x10, false), // Q
        (0x15, 0x13, false), // R
        (0x16, 0x1F, false), // S
        (0x17, 0x14, false), // T
        (0x18, 0x16, false), // U
        (0x19, 0x2F, false), // V
        (0x1A, 0x11, false), // W
        (0x1B, 0x2D, false), // X
        (0x1C, 0x15, false), // Y
        (0x1D, 0x2C, false), // Z
        (0x1E, 0x02, false), // 1
        (0x1F, 0x03, false), // 2
        (0x20, 0x04, false), // 3
        (0x21, 0x05, false), // 4
        (0x22, 0x06, false), // 5
        (0x23, 0x07, false), // 6
        (0x24, 0x08, false), // 7
        (0x25, 0x09, false), // 8
        (0x26, 0x0A, false), // 9
        (0x27, 0x0B, false), // 0
        (0x28, 0x1C, false), // Enter
        (0x29, 0x01, false), // Escape
        (0x2A, 0x0E, false), // Backspace
        (0x2B, 0x0F, false), // Tab
        (0x2C, 0x39, false), // Space
        (0x2D, 0x0C, false), // -
        (0x2E, 0x0D, false), // =
        (0x2F, 0x1A, false), // [
        (0x30, 0x1B, false), // ]
        (0x31, 0x2B, false), // \ (also ISO #, same scan code on Windows)
        (0x33, 0x27, false), // ;
        (0x34, 0x28, false), // '
        (0x35, 0x29, false), // `
        (0x36, 0x33, false), // ,
        (0x37, 0x34, false), // .
        (0x38, 0x35, false), // /
        (0x39, 0x3A, false), // Caps Lock
        (0x3A, 0x3B, false), // F1
        (0x3B, 0x3C, false), // F2
        (0x3C, 0x3D, false), // F3
        (0x3D, 0x3E, false), // F4
        (0x3E, 0x3F, false), // F5
        (0x3F, 0x40, false), // F6
        (0x40, 0x41, false), // F7
        (0x41, 0x42, false), // F8
        (0x42, 0x43, false), // F9
        (0x43, 0x44, false), // F10
        (0x44, 0x57, false), // F11
        (0x45, 0x58, false), // F12
        (0x46, 0x37, true),  // Print Screen
        (0x47, 0x46, false), // Scroll Lock
        (0x49, 0x52, true),  // Insert
        (0x4A, 0x47, true),  // Home
        (0x4B, 0x49, true),  // Page Up
        (0x4C, 0x53, true),  // Delete
        (0x4D, 0x4F, true),  // End
        (0x4E, 0x51, true),  // Page Down
        (0x4F, 0x4D, true),  // Right
        (0x50, 0x4B, true),  // Left
        (0x51, 0x50, true),  // Down
        (0x52, 0x48, true),  // Up
        (0x54, 0x35, true),  // Keypad /
        (0x55, 0x37, false), // Keypad *
        (0x56, 0x4A, false), // Keypad -
        (0x57, 0x4E, false), // Keypad +
        (0x58, 0x1C, true),  // Keypad Enter
        (0x59, 0x4F, false), // Keypad 1
        (0x5A, 0x50, false), // Keypad 2
        (0x5B, 0x51, false), // Keypad 3
        (0x5C, 0x4B, false), // Keypad 4
        (0x5D, 0x4C, false), // Keypad 5
        (0x5E, 0x4D, false), // Keypad 6
        (0x5F, 0x47, false), // Keypad 7
        (0x60, 0x48, false), // Keypad 8
        (0x61, 0x49, false), // Keypad 9
        (0x62, 0x52, false), // Keypad 0
        (0x63, 0x53, false), // Keypad .
        (0x64, 0x56, false), // ISO extra key (\|<>)
        (0x65, 0x5D, true),  // Application / Menu
        (0x66, 0x5E, true),  // Power
        (0x67, 0x59, false), // Keypad =
        (0x68, 0x64, false), // F13
        (0x69, 0x65, false), // F14
        (0x6A, 0x66, false), // F15
        (0x6B, 0x67, false), // F16
        (0x6C, 0x68, false), // F17
        (0x6D, 0x69, false), // F18
        (0x6E, 0x6A, false), // F19
        (0x6F, 0x6B, false), // F20
        (0x70, 0x6C, false), // F21
        (0x71, 0x6D, false), // F22
        (0x72, 0x6E, false), // F23
        (0x73, 0x76, false), // F24
        (0x85, 0x7E, false), // Keypad , (Brazilian)
        (0x87, 0x73, false), // International1 (JIS Ro)
        (0x88, 0x70, false), // International2 (Katakana/Hiragana)
        (0x89, 0x7D, false), // International3 (JIS Yen)
        (0x8A, 0x79, false), // International4 (Henkan)
        (0x8B, 0x7B, false), // International5 (Muhenkan)
        (0x90, 0x72, false), // LANG1 (Hangul)
        (0x91, 0x71, false), // LANG2 (Hanja)
        (0xE0, 0x1D, false), // Left Ctrl
        (0xE1, 0x2A, false), // Left Shift
        (0xE2, 0x38, false), // Left Alt
        (0xE3, 0x5B, true),  // Left Windows
        (0xE4, 0x1D, true),  // Right Ctrl
        (0xE5, 0x36, false), // Right Shift
        (0xE6, 0x38, true),  // Right Alt / AltGr
        (0xE7, 0x5C, true),  // Right Windows
    ];

    /// Keys Windows reports and injects most reliably by virtual-key code: (VK, page, usage).
    /// Pause and Num Lock share scan code 0x45; consumer keys are VK-only on many keyboards.
    const BY_VK: &[(u16, u16, u16)] = &[
        (0x13, PAGE_KEYBOARD, 0x48),  // VK_PAUSE
        (0x03, PAGE_KEYBOARD, 0x48),  // VK_CANCEL (Ctrl+Break): the Pause key
        (0x90, PAGE_KEYBOARD, 0x53),  // VK_NUMLOCK
        (0xAD, PAGE_CONSUMER, 0xE2),  // VK_VOLUME_MUTE
        (0xAE, PAGE_CONSUMER, 0xEA),  // VK_VOLUME_DOWN
        (0xAF, PAGE_CONSUMER, 0xE9),  // VK_VOLUME_UP
        (0xB0, PAGE_CONSUMER, 0xB5),  // VK_MEDIA_NEXT_TRACK
        (0xB1, PAGE_CONSUMER, 0xB6),  // VK_MEDIA_PREV_TRACK
        (0xB2, PAGE_CONSUMER, 0xB7),  // VK_MEDIA_STOP
        (0xB3, PAGE_CONSUMER, 0xCD),  // VK_MEDIA_PLAY_PAUSE
        (0xB4, PAGE_CONSUMER, 0x18A), // VK_LAUNCH_MAIL
        (0xB5, PAGE_CONSUMER, 0x183), // VK_LAUNCH_MEDIA_SELECT
        (0xB6, PAGE_CONSUMER, 0x194), // VK_LAUNCH_APP1
        (0xB7, PAGE_CONSUMER, 0x192), // VK_LAUNCH_APP2
        (0xA6, PAGE_CONSUMER, 0x224), // VK_BROWSER_BACK
        (0xA7, PAGE_CONSUMER, 0x225), // VK_BROWSER_FORWARD
        (0xA8, PAGE_CONSUMER, 0x227), // VK_BROWSER_REFRESH
        (0xA9, PAGE_CONSUMER, 0x226), // VK_BROWSER_STOP
        (0xAA, PAGE_CONSUMER, 0x221), // VK_BROWSER_SEARCH
        (0xAB, PAGE_CONSUMER, 0x22A), // VK_BROWSER_FAVORITES
        (0xAC, PAGE_CONSUMER, 0x223), // VK_BROWSER_HOME
        (0x5F, PAGE_DESKTOP, 0x82),   // VK_SLEEP
    ];

    /// Virtual keys for keys normally identified by scan code, used when an event arrives
    /// without one (software-generated input): (VK, HID keyboard usage).
    const VK_FALLBACK: &[(u16, u16)] = &[
        (0x08, 0x2A), // Backspace
        (0x09, 0x2B), // Tab
        (0x0D, 0x28), // Enter
        (0x10, 0xE1), // Shift
        (0x11, 0xE0), // Control
        (0x12, 0xE2), // Alt
        (0x14, 0x39), // Caps Lock
        (0x1B, 0x29), // Escape
        (0x20, 0x2C), // Space
        (0x21, 0x4B), // Page Up
        (0x22, 0x4E), // Page Down
        (0x23, 0x4D), // End
        (0x24, 0x4A), // Home
        (0x25, 0x50), // Left
        (0x26, 0x52), // Up
        (0x27, 0x4F), // Right
        (0x28, 0x51), // Down
        (0x2C, 0x46), // Print Screen
        (0x2D, 0x49), // Insert
        (0x2E, 0x4C), // Delete
        (0x5B, 0xE3), // Left Windows
        (0x5C, 0xE7), // Right Windows
        (0x5D, 0x65), // Menu
        (0x60, 0x62), // Numpad 0
        (0x61, 0x59), // Numpad 1
        (0x62, 0x5A), // Numpad 2
        (0x63, 0x5B), // Numpad 3
        (0x64, 0x5C), // Numpad 4
        (0x65, 0x5D), // Numpad 5
        (0x66, 0x5E), // Numpad 6
        (0x67, 0x5F), // Numpad 7
        (0x68, 0x60), // Numpad 8
        (0x69, 0x61), // Numpad 9
        (0x6A, 0x55), // Multiply
        (0x6B, 0x57), // Add
        (0x6D, 0x56), // Subtract
        (0x6E, 0x63), // Decimal
        (0x6F, 0x54), // Divide
        (0x91, 0x47), // Scroll Lock
        (0xA0, 0xE1), // Left Shift
        (0xA1, 0xE5), // Right Shift
        (0xA2, 0xE0), // Left Ctrl
        (0xA3, 0xE4), // Right Ctrl
        (0xA4, 0xE2), // Left Alt
        (0xA5, 0xE6), // Right Alt
        (0xBA, 0x33), // ;
        (0xBB, 0x2E), // =
        (0xBC, 0x36), // ,
        (0xBD, 0x2D), // -
        (0xBE, 0x37), // .
        (0xBF, 0x38), // /
        (0xC0, 0x35), // `
        (0xDB, 0x2F), // [
        (0xDC, 0x31), // \
        (0xDD, 0x30), // ]
        (0xDE, 0x34), // '
        (0xE2, 0x64), // OEM_102 (ISO extra key)
    ];

    /// Convert a key reported by Windows to its HID code. `scan` may include the 0x200 marker
    /// Windows sets on the fake Left Ctrl it sends before AltGr; that one returns `None` (every
    /// receiver produces AltGr from Right Alt on its own).
    pub fn to_hid(vk: u16, scan: u16, extended: bool) -> Option<KeyCode> {
        if scan & 0x200 != 0 {
            return None;
        }
        let scan = scan & 0xff;
        if let Some(&(_, p, u)) = BY_VK.iter().find(|&&(v, _, _)| v == vk) {
            return Some(KeyCode::new(p, u));
        }
        if scan != 0 {
            if let Some(&(u, _, _)) = SCAN.iter().find(|&&(_, s, e)| s == scan && e == extended) {
                return Some(KeyCode::kb(u));
            }
            // Some keyboards set the E0 prefix on keys that don't need it (or omit it).
            if let Some(&(u, _, _)) = SCAN.iter().find(|&&(_, s, _)| s == scan) {
                if vk == 0 || from_vk(vk).is_none_or(|c| c.usage == u) {
                    return Some(KeyCode::kb(u));
                }
            }
        }
        from_vk(vk).or_else(|| (vk > 0 && vk < 256).then(|| KeyCode::new(PAGE_WINDOWS_VK, vk)))
    }

    fn from_vk(vk: u16) -> Option<KeyCode> {
        if let Some(c) = hid::letter(vk as u8).filter(|_| (0x41..=0x5A).contains(&vk)) {
            return Some(c);
        }
        if (0x30..=0x39).contains(&vk) {
            return hid::digit(vk as u8);
        }
        if (0x70..=0x87).contains(&vk) {
            return hid::function(vk - 0x70 + 1);
        }
        VK_FALLBACK
            .iter()
            .find(|&&(v, _)| v == vk)
            .map(|&(_, u)| KeyCode::kb(u))
    }

    /// How a Windows receiver should inject a HID code: by scan code when `scan != 0`
    /// (the receiver's layout picks the character), otherwise by virtual key.
    pub fn from_hid(code: KeyCode) -> Option<WinKey> {
        match code.page {
            PAGE_KEYBOARD => {
                if let Some(&(vk, _, _)) = BY_VK
                    .iter()
                    .find(|&&(v, p, u)| p == code.page && u == code.usage && v != 0x03)
                {
                    return Some(WinKey {
                        vk,
                        scan: 0,
                        extended: false,
                    });
                }
                SCAN.iter()
                    .find(|&&(u, _, _)| u == code.usage)
                    .map(|&(_, scan, extended)| WinKey {
                        vk: 0,
                        scan,
                        extended,
                    })
            }
            PAGE_WINDOWS_VK if code.usage > 0 && code.usage < 256 => Some(WinKey {
                vk: code.usage,
                scan: 0,
                extended: false,
            }),
            _ => BY_VK
                .iter()
                .find(|&&(_, p, u)| p == code.page && u == code.usage)
                .map(|&(vk, _, _)| WinKey {
                    vk,
                    scan: 0,
                    // Media and browser keys are extended keys on real keyboards.
                    extended: true,
                }),
        }
    }

    /// Slot of a key in protocol 1 snapshots: `scan | extended << 8`, or 512 + VK.
    pub fn legacy_slot(k: WinKey) -> u16 {
        if k.scan != 0 && k.scan < 0x100 {
            k.scan | ((k.extended as u16) << 8)
        } else {
            512 + (k.vk & 0xff)
        }
    }

    /// Inverse of [`legacy_slot`].
    pub fn from_legacy_slot(slot: u16) -> WinKey {
        if slot >= 512 {
            WinKey {
                vk: slot - 512,
                scan: 0,
                extended: false,
            }
        } else {
            WinKey {
                vk: 0,
                scan: slot & 0xff,
                extended: slot & 0x100 != 0,
            }
        }
    }
    #[cfg(test)]
    pub(crate) mod tests_support {
        pub fn scan_table() -> &'static [(u16, u16, bool)] {
            super::SCAN
        }
    }
}

/// Linux evdev key codes (`linux/input-event-codes.h`). X11 key codes are evdev + 8.
pub mod evdev {
    use super::*;

    /// (HID page, HID usage, evdev code).
    const TABLE: &[(u16, u16, u16)] = &[
        (PAGE_KEYBOARD, 0x04, 30),   // A
        (PAGE_KEYBOARD, 0x05, 48),   // B
        (PAGE_KEYBOARD, 0x06, 46),   // C
        (PAGE_KEYBOARD, 0x07, 32),   // D
        (PAGE_KEYBOARD, 0x08, 18),   // E
        (PAGE_KEYBOARD, 0x09, 33),   // F
        (PAGE_KEYBOARD, 0x0A, 34),   // G
        (PAGE_KEYBOARD, 0x0B, 35),   // H
        (PAGE_KEYBOARD, 0x0C, 23),   // I
        (PAGE_KEYBOARD, 0x0D, 36),   // J
        (PAGE_KEYBOARD, 0x0E, 37),   // K
        (PAGE_KEYBOARD, 0x0F, 38),   // L
        (PAGE_KEYBOARD, 0x10, 50),   // M
        (PAGE_KEYBOARD, 0x11, 49),   // N
        (PAGE_KEYBOARD, 0x12, 24),   // O
        (PAGE_KEYBOARD, 0x13, 25),   // P
        (PAGE_KEYBOARD, 0x14, 16),   // Q
        (PAGE_KEYBOARD, 0x15, 19),   // R
        (PAGE_KEYBOARD, 0x16, 31),   // S
        (PAGE_KEYBOARD, 0x17, 20),   // T
        (PAGE_KEYBOARD, 0x18, 22),   // U
        (PAGE_KEYBOARD, 0x19, 47),   // V
        (PAGE_KEYBOARD, 0x1A, 17),   // W
        (PAGE_KEYBOARD, 0x1B, 45),   // X
        (PAGE_KEYBOARD, 0x1C, 21),   // Y
        (PAGE_KEYBOARD, 0x1D, 44),   // Z
        (PAGE_KEYBOARD, 0x1E, 2),    // 1
        (PAGE_KEYBOARD, 0x1F, 3),    // 2
        (PAGE_KEYBOARD, 0x20, 4),    // 3
        (PAGE_KEYBOARD, 0x21, 5),    // 4
        (PAGE_KEYBOARD, 0x22, 6),    // 5
        (PAGE_KEYBOARD, 0x23, 7),    // 6
        (PAGE_KEYBOARD, 0x24, 8),    // 7
        (PAGE_KEYBOARD, 0x25, 9),    // 8
        (PAGE_KEYBOARD, 0x26, 10),   // 9
        (PAGE_KEYBOARD, 0x27, 11),   // 0
        (PAGE_KEYBOARD, 0x28, 28),   // Enter
        (PAGE_KEYBOARD, 0x29, 1),    // Escape
        (PAGE_KEYBOARD, 0x2A, 14),   // Backspace
        (PAGE_KEYBOARD, 0x2B, 15),   // Tab
        (PAGE_KEYBOARD, 0x2C, 57),   // Space
        (PAGE_KEYBOARD, 0x2D, 12),   // -
        (PAGE_KEYBOARD, 0x2E, 13),   // =
        (PAGE_KEYBOARD, 0x2F, 26),   // [
        (PAGE_KEYBOARD, 0x30, 27),   // ]
        (PAGE_KEYBOARD, 0x31, 43),   // backslash
        (PAGE_KEYBOARD, 0x33, 39),   // ;
        (PAGE_KEYBOARD, 0x34, 40),   // '
        (PAGE_KEYBOARD, 0x35, 41),   // `
        (PAGE_KEYBOARD, 0x36, 51),   // ,
        (PAGE_KEYBOARD, 0x37, 52),   // .
        (PAGE_KEYBOARD, 0x38, 53),   // /
        (PAGE_KEYBOARD, 0x39, 58),   // Caps Lock
        (PAGE_KEYBOARD, 0x3A, 59),   // F1
        (PAGE_KEYBOARD, 0x3B, 60),   // F2
        (PAGE_KEYBOARD, 0x3C, 61),   // F3
        (PAGE_KEYBOARD, 0x3D, 62),   // F4
        (PAGE_KEYBOARD, 0x3E, 63),   // F5
        (PAGE_KEYBOARD, 0x3F, 64),   // F6
        (PAGE_KEYBOARD, 0x40, 65),   // F7
        (PAGE_KEYBOARD, 0x41, 66),   // F8
        (PAGE_KEYBOARD, 0x42, 67),   // F9
        (PAGE_KEYBOARD, 0x43, 68),   // F10
        (PAGE_KEYBOARD, 0x44, 87),   // F11
        (PAGE_KEYBOARD, 0x45, 88),   // F12
        (PAGE_KEYBOARD, 0x46, 99),   // Print Screen (SysRq)
        (PAGE_KEYBOARD, 0x47, 70),   // Scroll Lock
        (PAGE_KEYBOARD, 0x48, 119),  // Pause
        (PAGE_KEYBOARD, 0x49, 110),  // Insert
        (PAGE_KEYBOARD, 0x4A, 102),  // Home
        (PAGE_KEYBOARD, 0x4B, 104),  // Page Up
        (PAGE_KEYBOARD, 0x4C, 111),  // Delete
        (PAGE_KEYBOARD, 0x4D, 107),  // End
        (PAGE_KEYBOARD, 0x4E, 109),  // Page Down
        (PAGE_KEYBOARD, 0x4F, 106),  // Right
        (PAGE_KEYBOARD, 0x50, 105),  // Left
        (PAGE_KEYBOARD, 0x51, 108),  // Down
        (PAGE_KEYBOARD, 0x52, 103),  // Up
        (PAGE_KEYBOARD, 0x53, 69),   // Num Lock
        (PAGE_KEYBOARD, 0x54, 98),   // Keypad /
        (PAGE_KEYBOARD, 0x55, 55),   // Keypad *
        (PAGE_KEYBOARD, 0x56, 74),   // Keypad -
        (PAGE_KEYBOARD, 0x57, 78),   // Keypad +
        (PAGE_KEYBOARD, 0x58, 96),   // Keypad Enter
        (PAGE_KEYBOARD, 0x59, 79),   // Keypad 1
        (PAGE_KEYBOARD, 0x5A, 80),   // Keypad 2
        (PAGE_KEYBOARD, 0x5B, 81),   // Keypad 3
        (PAGE_KEYBOARD, 0x5C, 75),   // Keypad 4
        (PAGE_KEYBOARD, 0x5D, 76),   // Keypad 5
        (PAGE_KEYBOARD, 0x5E, 77),   // Keypad 6
        (PAGE_KEYBOARD, 0x5F, 71),   // Keypad 7
        (PAGE_KEYBOARD, 0x60, 72),   // Keypad 8
        (PAGE_KEYBOARD, 0x61, 73),   // Keypad 9
        (PAGE_KEYBOARD, 0x62, 82),   // Keypad 0
        (PAGE_KEYBOARD, 0x63, 83),   // Keypad .
        (PAGE_KEYBOARD, 0x64, 86),   // ISO extra key (KEY_102ND)
        (PAGE_KEYBOARD, 0x65, 127),  // Menu (KEY_COMPOSE)
        (PAGE_KEYBOARD, 0x66, 116),  // Power
        (PAGE_KEYBOARD, 0x67, 117),  // Keypad =
        (PAGE_KEYBOARD, 0x68, 183),  // F13
        (PAGE_KEYBOARD, 0x69, 184),  // F14
        (PAGE_KEYBOARD, 0x6A, 185),  // F15
        (PAGE_KEYBOARD, 0x6B, 186),  // F16
        (PAGE_KEYBOARD, 0x6C, 187),  // F17
        (PAGE_KEYBOARD, 0x6D, 188),  // F18
        (PAGE_KEYBOARD, 0x6E, 189),  // F19
        (PAGE_KEYBOARD, 0x6F, 190),  // F20
        (PAGE_KEYBOARD, 0x70, 191),  // F21
        (PAGE_KEYBOARD, 0x71, 192),  // F22
        (PAGE_KEYBOARD, 0x72, 193),  // F23
        (PAGE_KEYBOARD, 0x73, 194),  // F24
        (PAGE_KEYBOARD, 0x85, 121),  // Keypad ,
        (PAGE_KEYBOARD, 0x87, 89),   // Ro
        (PAGE_KEYBOARD, 0x88, 93),   // Katakana/Hiragana
        (PAGE_KEYBOARD, 0x89, 124),  // Yen
        (PAGE_KEYBOARD, 0x8A, 92),   // Henkan
        (PAGE_KEYBOARD, 0x8B, 94),   // Muhenkan
        (PAGE_KEYBOARD, 0x90, 122),  // Hangul
        (PAGE_KEYBOARD, 0x91, 123),  // Hanja
        (PAGE_KEYBOARD, 0xE0, 29),   // Left Ctrl
        (PAGE_KEYBOARD, 0xE1, 42),   // Left Shift
        (PAGE_KEYBOARD, 0xE2, 56),   // Left Alt
        (PAGE_KEYBOARD, 0xE3, 125),  // Left Meta
        (PAGE_KEYBOARD, 0xE4, 97),   // Right Ctrl
        (PAGE_KEYBOARD, 0xE5, 54),   // Right Shift
        (PAGE_KEYBOARD, 0xE6, 100),  // Right Alt
        (PAGE_KEYBOARD, 0xE7, 126),  // Right Meta
        (PAGE_CONSUMER, 0xE2, 113),  // Mute
        (PAGE_CONSUMER, 0xEA, 114),  // Volume down
        (PAGE_CONSUMER, 0xE9, 115),  // Volume up
        (PAGE_CONSUMER, 0xB5, 163),  // Next track
        (PAGE_CONSUMER, 0xB6, 165),  // Previous track
        (PAGE_CONSUMER, 0xB7, 166),  // Stop
        (PAGE_CONSUMER, 0xCD, 164),  // Play/pause
        (PAGE_CONSUMER, 0x18A, 155), // Mail
        (PAGE_CONSUMER, 0x183, 226), // Media select
        (PAGE_CONSUMER, 0x194, 157), // Computer
        (PAGE_CONSUMER, 0x192, 140), // Calculator
        (PAGE_CONSUMER, 0x224, 158), // Back
        (PAGE_CONSUMER, 0x225, 159), // Forward
        (PAGE_CONSUMER, 0x227, 173), // Refresh
        (PAGE_CONSUMER, 0x226, 128), // Stop (browser)
        (PAGE_CONSUMER, 0x221, 217), // Search
        (PAGE_CONSUMER, 0x22A, 156), // Bookmarks
        (PAGE_CONSUMER, 0x223, 172), // Home page
        (PAGE_CONSUMER, 0x6F, 225),  // Brightness up
        (PAGE_CONSUMER, 0x70, 224),  // Brightness down
        (PAGE_DESKTOP, 0x82, 142),   // Sleep
        (PAGE_DESKTOP, 0x83, 143),   // Wake up
    ];

    /// evdev code for a HID key, `None` if Linux has no such key.
    pub fn from_hid(code: KeyCode) -> Option<u16> {
        TABLE
            .iter()
            .find(|&&(p, u, _)| p == code.page && u == code.usage)
            .map(|&(_, _, e)| e)
    }

    /// HID key for an evdev code.
    pub fn to_hid(evdev: u16) -> Option<KeyCode> {
        TABLE
            .iter()
            .find(|&&(_, _, e)| e == evdev)
            .map(|&(p, u, _)| KeyCode::new(p, u))
    }

    /// Every evdev key code FlowKVM can type (to declare on a uinput device).
    pub fn all() -> impl Iterator<Item = u16> {
        TABLE.iter().map(|&(_, _, e)| e)
    }

    #[cfg(test)]
    pub(crate) fn table() -> &'static [(u16, u16, u16)] {
        TABLE
    }
}

/// macOS virtual key codes (`kVK_*` in Carbon `Events.h`) and media keys (`NX_KEYTYPE_*`).
pub mod macos {
    use super::*;

    /// (HID keyboard usage, kVK). The first entry for a kVK is the one it maps back to.
    const TABLE: &[(u16, u16)] = &[
        (0x04, 0x00), // A
        (0x05, 0x0B), // B
        (0x06, 0x08), // C
        (0x07, 0x02), // D
        (0x08, 0x0E), // E
        (0x09, 0x03), // F
        (0x0A, 0x05), // G
        (0x0B, 0x04), // H
        (0x0C, 0x22), // I
        (0x0D, 0x26), // J
        (0x0E, 0x28), // K
        (0x0F, 0x25), // L
        (0x10, 0x2E), // M
        (0x11, 0x2D), // N
        (0x12, 0x1F), // O
        (0x13, 0x23), // P
        (0x14, 0x0C), // Q
        (0x15, 0x0F), // R
        (0x16, 0x01), // S
        (0x17, 0x11), // T
        (0x18, 0x20), // U
        (0x19, 0x09), // V
        (0x1A, 0x0D), // W
        (0x1B, 0x07), // X
        (0x1C, 0x10), // Y
        (0x1D, 0x06), // Z
        (0x1E, 0x12), // 1
        (0x1F, 0x13), // 2
        (0x20, 0x14), // 3
        (0x21, 0x15), // 4
        (0x22, 0x17), // 5
        (0x23, 0x16), // 6
        (0x24, 0x1A), // 7
        (0x25, 0x1C), // 8
        (0x26, 0x19), // 9
        (0x27, 0x1D), // 0
        (0x28, 0x24), // Return
        (0x29, 0x35), // Escape
        (0x2A, 0x33), // Backspace (kVK_Delete)
        (0x2B, 0x30), // Tab
        (0x2C, 0x31), // Space
        (0x2D, 0x1B), // -
        (0x2E, 0x18), // =
        (0x2F, 0x21), // [
        (0x30, 0x1E), // ]
        (0x31, 0x2A), // backslash
        (0x33, 0x29), // ;
        (0x34, 0x27), // '
        (0x35, 0x32), // `
        (0x36, 0x2B), // ,
        (0x37, 0x2F), // .
        (0x38, 0x2C), // /
        (0x39, 0x39), // Caps Lock
        (0x3A, 0x7A), // F1
        (0x3B, 0x78), // F2
        (0x3C, 0x63), // F3
        (0x3D, 0x76), // F4
        (0x3E, 0x60), // F5
        (0x3F, 0x61), // F6
        (0x40, 0x62), // F7
        (0x41, 0x64), // F8
        (0x42, 0x65), // F9
        (0x43, 0x6D), // F10
        (0x44, 0x67), // F11
        (0x45, 0x6F), // F12
        (0x49, 0x72), // Insert (kVK_Help)
        (0x4A, 0x73), // Home
        (0x4B, 0x74), // Page Up
        (0x4C, 0x75), // Delete (kVK_ForwardDelete)
        (0x4D, 0x77), // End
        (0x4E, 0x79), // Page Down
        (0x4F, 0x7C), // Right
        (0x50, 0x7B), // Left
        (0x51, 0x7D), // Down
        (0x52, 0x7E), // Up
        (0x53, 0x47), // Num Lock (kVK_ANSI_KeypadClear)
        (0x54, 0x4B), // Keypad /
        (0x55, 0x43), // Keypad *
        (0x56, 0x4E), // Keypad -
        (0x57, 0x45), // Keypad +
        (0x58, 0x4C), // Keypad Enter
        (0x59, 0x53), // Keypad 1
        (0x5A, 0x54), // Keypad 2
        (0x5B, 0x55), // Keypad 3
        (0x5C, 0x56), // Keypad 4
        (0x5D, 0x57), // Keypad 5
        (0x5E, 0x58), // Keypad 6
        (0x5F, 0x59), // Keypad 7
        (0x60, 0x5B), // Keypad 8
        (0x61, 0x5C), // Keypad 9
        (0x62, 0x52), // Keypad 0
        (0x63, 0x41), // Keypad .
        (0x64, 0x0A), // ISO extra key (kVK_ISO_Section)
        (0x65, 0x6E), // Menu (kVK_ContextualMenu)
        (0x67, 0x51), // Keypad =
        (0x68, 0x69), // F13
        (0x69, 0x6B), // F14
        (0x6A, 0x71), // F15
        (0x6B, 0x6A), // F16
        (0x6C, 0x40), // F17
        (0x6D, 0x4F), // F18
        (0x6E, 0x50), // F19
        (0x6F, 0x5A), // F20
        (0x85, 0x5F), // Keypad , (kVK_JIS_KeypadComma)
        (0x87, 0x5E), // Ro (kVK_JIS_Underscore)
        (0x89, 0x5D), // Yen
        (0x90, 0x68), // LANG1 (kVK_JIS_Kana)
        (0x91, 0x66), // LANG2 (kVK_JIS_Eisu)
        (0xE0, 0x3B), // Left Ctrl
        (0xE1, 0x38), // Left Shift
        (0xE2, 0x3A), // Left Option
        (0xE3, 0x37), // Left Command
        (0xE4, 0x3E), // Right Ctrl
        (0xE5, 0x3C), // Right Shift
        (0xE6, 0x3D), // Right Option
        (0xE7, 0x36), // Right Command
        // PC keys Macs don't have land on the keys Apple keyboards put in their place.
        (0x46, 0x69), // Print Screen -> F13
        (0x47, 0x6B), // Scroll Lock -> F14
        (0x48, 0x71), // Pause -> F15
    ];

    /// Media keys macOS posts as system-defined events: (HID page, usage, NX_KEYTYPE).
    const MEDIA: &[(u16, u16, u8)] = &[
        (PAGE_CONSUMER, 0xE9, 0),  // NX_KEYTYPE_SOUND_UP
        (PAGE_CONSUMER, 0xEA, 1),  // NX_KEYTYPE_SOUND_DOWN
        (PAGE_CONSUMER, 0x6F, 2),  // NX_KEYTYPE_BRIGHTNESS_UP
        (PAGE_CONSUMER, 0x70, 3),  // NX_KEYTYPE_BRIGHTNESS_DOWN
        (PAGE_CONSUMER, 0xE2, 7),  // NX_KEYTYPE_MUTE
        (PAGE_CONSUMER, 0xCD, 16), // NX_KEYTYPE_PLAY
        (PAGE_CONSUMER, 0xB5, 17), // NX_KEYTYPE_NEXT
        (PAGE_CONSUMER, 0xB6, 18), // NX_KEYTYPE_PREVIOUS
    ];

    /// kVK for a HID key, `None` if the Mac has no equivalent.
    pub fn from_hid(code: KeyCode) -> Option<u16> {
        if code.page != PAGE_KEYBOARD {
            return None;
        }
        TABLE
            .iter()
            .find(|&&(u, _)| u == code.usage)
            .map(|&(_, k)| k)
    }

    /// HID key for a kVK.
    pub fn to_hid(kvk: u16) -> Option<KeyCode> {
        TABLE
            .iter()
            .find(|&&(_, k)| k == kvk)
            .map(|&(u, _)| KeyCode::kb(u))
    }

    /// NX_KEYTYPE for a media key.
    pub fn media_from_hid(code: KeyCode) -> Option<u8> {
        MEDIA
            .iter()
            .find(|&&(p, u, _)| p == code.page && u == code.usage)
            .map(|&(_, _, nx)| nx)
    }

    /// HID key for an NX_KEYTYPE media key.
    pub fn media_to_hid(nx: u8) -> Option<KeyCode> {
        MEDIA
            .iter()
            .find(|&&(_, _, n)| n == nx)
            .map(|&(p, u, _)| KeyCode::new(p, u))
    }

    #[cfg(test)]
    pub(crate) fn table() -> &'static [(u16, u16)] {
        TABLE
    }
}

#[cfg(test)]
mod tests {
    use super::windows::*;
    use super::*;

    #[test]
    fn slots_round_trip_and_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for s in 0..KEY_SLOTS as u16 {
            if let Some(c) = KeyCode::from_slot(s) {
                assert_eq!(c.slot(), Some(s), "{c:?}");
                assert!(seen.insert(c));
            }
        }
        assert!(SPECIAL.len() <= SLOT_VK - SLOT_SPECIAL);
        assert_eq!(KeyCode::kb(0).slot(), None);
        assert_eq!(KeyCode::new(0x0C, 0x999).slot(), None);
    }

    #[test]
    fn every_scan_entry_round_trips() {
        for &(u, scan, ext) in super::windows::tests_support::scan_table() {
            let code = KeyCode::kb(u);
            let w = from_hid(code).expect("mapped");
            if w.scan != 0 {
                assert_eq!((w.scan, w.extended), (scan, ext), "usage 0x{u:02x}");
            }
            assert_eq!(
                to_hid(w.vk, w.scan, w.extended),
                Some(code),
                "usage 0x{u:02x}"
            );
            assert_eq!(to_hid(0, scan, ext), Some(code), "scan 0x{scan:02x}");
        }
    }

    #[test]
    fn special_keys() {
        // Pause and Num Lock share scan 0x45; the VK decides.
        assert_eq!(to_hid(0x13, 0x45, false), Some(hid::PAUSE));
        assert_eq!(to_hid(0x90, 0x45, true), Some(hid::NUM_LOCK));
        assert_eq!(from_hid(hid::PAUSE).unwrap().vk, 0x13);
        assert_eq!(from_hid(hid::NUM_LOCK).unwrap().vk, 0x90);
        // Ctrl+Break is the Pause key.
        assert_eq!(to_hid(0x03, 0x46, true), Some(hid::PAUSE));
        // Fake Left Ctrl before AltGr is dropped; AltGr itself is Right Alt.
        assert_eq!(to_hid(0xA2, 0x21D, false), None);
        assert_eq!(to_hid(0xA5, 0x38, true), Some(hid::RIGHT_ALT));
        // Left vs right modifiers.
        assert_eq!(to_hid(0xA2, 0x1D, false), Some(hid::LEFT_CTRL));
        assert_eq!(to_hid(0xA3, 0x1D, true), Some(hid::RIGHT_CTRL));
        // Keypad Enter vs Enter, Print Screen.
        assert_eq!(to_hid(0x0D, 0x1C, true), Some(KeyCode::kb(0x58)));
        assert_eq!(to_hid(0x0D, 0x1C, false), Some(hid::ENTER));
        assert_eq!(to_hid(0x2C, 0x37, true), Some(hid::PRINT_SCREEN));
        // ISO key.
        assert_eq!(to_hid(0xE2, 0x56, false), Some(KeyCode::kb(0x64)));
        // Media keys travel on the consumer page and inject by VK.
        let mute = to_hid(0xAD, 0x20, true).unwrap();
        assert_eq!(mute, KeyCode::new(PAGE_CONSUMER, 0xE2));
        assert_eq!(from_hid(mute).unwrap().vk, 0xAD);
        // A scan-less software key falls back to the VK.
        assert_eq!(to_hid(0x41, 0, false), hid::letter(b'A'));
        assert_eq!(to_hid(0x7B, 0, false), hid::function(12));
        // Unknown VKs ride on the vendor page.
        let odd = to_hid(0xE5, 0, false).unwrap();
        assert_eq!(odd.page, PAGE_WINDOWS_VK);
        assert_eq!(from_hid(odd).unwrap().vk, 0xE5);
    }

    #[test]
    fn legacy_slots() {
        let k = WinKey {
            vk: 0,
            scan: 0x38,
            extended: true,
        };
        assert_eq!(from_legacy_slot(legacy_slot(k)), k);
        let v = WinKey {
            vk: 0x90,
            scan: 0,
            extended: false,
        };
        assert_eq!(from_legacy_slot(legacy_slot(v)), v);
    }

    #[test]
    fn evdev_table_is_consistent() {
        let mut seen = std::collections::HashSet::new();
        for &(p, u, e) in super::evdev::table() {
            let code = KeyCode::new(p, u);
            assert!(code.slot().is_some(), "{code:?} has no slot");
            assert!(seen.insert(e), "evdev {e} listed twice");
            assert_eq!(super::evdev::from_hid(code), Some(e));
            assert_eq!(super::evdev::to_hid(e), Some(code));
        }
        // Every Windows-mappable keyboard key also exists on Linux.
        for &(u, _, _) in super::windows::tests_support::scan_table() {
            assert!(
                super::evdev::from_hid(KeyCode::kb(u)).is_some(),
                "usage 0x{u:02x}"
            );
        }
        assert_eq!(super::evdev::from_hid(hid::A), Some(30));
        assert_eq!(super::evdev::from_hid(hid::RIGHT_ALT), Some(100));
    }

    #[test]
    fn macos_table_is_consistent() {
        for &(u, k) in super::macos::table() {
            let code = KeyCode::kb(u);
            assert!(code.slot().is_some());
            assert_eq!(super::macos::from_hid(code), Some(k), "usage 0x{u:02x}");
            // Round trip, except PC-only keys folded onto F13-F15.
            let back = super::macos::to_hid(k).unwrap();
            if ![0x46, 0x47, 0x48].contains(&u) {
                assert_eq!(back, code, "kVK 0x{k:02x}");
            }
        }
        assert_eq!(super::macos::from_hid(hid::LEFT_META), Some(0x37));
        assert_eq!(super::macos::from_hid(hid::A), Some(0x00));
        assert_eq!(super::macos::to_hid(0x0A), Some(KeyCode::kb(0x64)));
        let play = KeyCode::new(PAGE_CONSUMER, 0xCD);
        assert_eq!(super::macos::media_from_hid(play), Some(16));
        assert_eq!(super::macos::media_to_hid(16), Some(play));
    }
}
