//! Emergency hotkey parsing and matching. Matching runs inside the keyboard hook, so it uses a
//! fixed-size modifier tracker fed by every key event (including suppressed ones).

use flowkvm_protocol::keys::hid;
use flowkvm_protocol::KeyCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Windows key / Command / Super.
    pub win: bool,
    pub key: KeyCode,
}

fn key_name_to_code(name: &str) -> Option<KeyCode> {
    let n = name.to_ascii_uppercase();
    if n.len() == 1 {
        let c = n.as_bytes()[0];
        return hid::letter(c).or_else(|| hid::digit(c));
    }
    if let Some(num) = n.strip_prefix('F') {
        if let Ok(i) = num.parse::<u16>() {
            return hid::function(i);
        }
    }
    Some(match n.as_str() {
        "ESC" | "ESCAPE" => hid::ESCAPE,
        "PAUSE" | "BREAK" => hid::PAUSE,
        "SCROLLLOCK" | "SCROLL" => hid::SCROLL_LOCK,
        "INSERT" | "INS" => hid::INSERT,
        "DELETE" | "DEL" => hid::DELETE,
        "HOME" => hid::HOME,
        "END" => hid::END,
        "PAGEUP" | "PGUP" => hid::PAGE_UP,
        "PAGEDOWN" | "PGDN" => hid::PAGE_DOWN,
        "SPACE" => hid::SPACE,
        "BACKSPACE" => hid::BACKSPACE,
        "TAB" => hid::TAB,
        "ENTER" | "RETURN" => hid::ENTER,
        "PRINTSCREEN" | "PRTSC" => hid::PRINT_SCREEN,
        "LEFT" => hid::LEFT,
        "UP" => hid::UP,
        "RIGHT" => hid::RIGHT,
        "DOWN" => hid::DOWN,
        _ => return None,
    })
}

/// Any single key by name, modifiers included ("CapsLock", "RightAlt", "Win", "F5", "A"), for
/// key mappings.
pub fn key_by_name(name: &str) -> Option<KeyCode> {
    let n: String = name
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    Some(match n.as_str() {
        "CAPSLOCK" | "CAPS" => hid::CAPS_LOCK,
        "NUMLOCK" => hid::NUM_LOCK,
        "CTRL" | "LEFTCTRL" | "LCTRL" | "CONTROL" => hid::LEFT_CTRL,
        "RIGHTCTRL" | "RCTRL" => hid::RIGHT_CTRL,
        "SHIFT" | "LEFTSHIFT" | "LSHIFT" => hid::LEFT_SHIFT,
        "RIGHTSHIFT" | "RSHIFT" => hid::RIGHT_SHIFT,
        "ALT" | "LEFTALT" | "LALT" | "OPTION" => hid::LEFT_ALT,
        "RIGHTALT" | "RALT" | "ALTGR" => hid::RIGHT_ALT,
        "WIN" | "WINDOWS" | "CMD" | "COMMAND" | "META" | "SUPER" | "LEFTWIN" | "LWIN" => {
            hid::LEFT_META
        }
        "RIGHTWIN" | "RWIN" | "RIGHTCMD" => hid::RIGHT_META,
        "MENU" | "APPS" => KeyCode::kb(0x65),
        _ => return key_name_to_code(&n),
    })
}

impl Hotkey {
    /// Parse e.g. `Ctrl+Alt+Shift+F12`. Requires at least one modifier and exactly one key.
    pub fn parse(s: &str) -> Result<Self, String> {
        let mut hk = Hotkey {
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
            key: KeyCode::kb(0),
        };
        let mut have_key = false;
        for part in s.split('+').map(|p| p.trim()).filter(|p| !p.is_empty()) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => hk.ctrl = true,
                "alt" | "option" => hk.alt = true,
                "shift" => hk.shift = true,
                "win" | "super" | "meta" | "cmd" | "command" => hk.win = true,
                _ => {
                    if have_key {
                        return Err(format!("hotkey '{s}' has more than one key"));
                    }
                    hk.key = key_name_to_code(part)
                        .ok_or_else(|| format!("unknown key '{part}' in hotkey"))?;
                    have_key = true;
                }
            }
        }
        if !have_key {
            return Err(format!("hotkey '{s}' has no key"));
        }
        if !(hk.ctrl || hk.alt || hk.shift || hk.win) {
            return Err(format!("hotkey '{s}' needs at least one modifier"));
        }
        Ok(hk)
    }
}

/// Physical modifier state tracked from capture events (left and right separately).
#[derive(Debug, Default, Clone, Copy)]
pub struct Modifiers {
    /// Bit per HID modifier usage 0xE0..=0xE7.
    down: u8,
}

impl Modifiers {
    pub fn update(&mut self, code: KeyCode, down: bool) {
        if code.is_modifier() {
            let bit = 1u8 << (code.usage - 0xE0);
            if down {
                self.down |= bit;
            } else {
                self.down &= !bit;
            }
        }
    }

    fn any(&self, left: KeyCode, right: KeyCode) -> bool {
        let l = 1u8 << (left.usage - 0xE0);
        let r = 1u8 << (right.usage - 0xE0);
        self.down & (l | r) != 0
    }

    pub fn matches(&self, hk: &Hotkey, code: KeyCode) -> bool {
        code == hk.key && self.same_modifiers(hk)
    }

    /// Exactly the modifiers of `hk` are held (its key is ignored).
    pub fn same_modifiers(&self, hk: &Hotkey) -> bool {
        self.any(hid::LEFT_CTRL, hid::RIGHT_CTRL) == hk.ctrl
            && self.any(hid::LEFT_ALT, hid::RIGHT_ALT) == hk.alt
            && self.any(hid::LEFT_SHIFT, hid::RIGHT_SHIFT) == hk.shift
            && self.any(hid::LEFT_META, hid::RIGHT_META) == hk.win
    }

    /// Any modifier key is held.
    pub fn any_held(&self) -> bool {
        self.down != 0
    }

    /// A modifier is held (left or right).
    pub fn held(&self, m: ModKey) -> bool {
        match m {
            ModKey::Ctrl => self.any(hid::LEFT_CTRL, hid::RIGHT_CTRL),
            ModKey::Alt => self.any(hid::LEFT_ALT, hid::RIGHT_ALT),
            ModKey::Shift => self.any(hid::LEFT_SHIFT, hid::RIGHT_SHIFT),
            ModKey::Win => self.any(hid::LEFT_META, hid::RIGHT_META),
        }
    }
}

/// One modifier key, either side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModKey {
    Ctrl,
    Alt,
    Shift,
    /// Windows key / Command / Super.
    Win,
}

impl ModKey {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ModKey::Ctrl,
            "alt" | "option" => ModKey::Alt,
            "shift" => ModKey::Shift,
            "win" | "super" | "meta" | "cmd" | "command" => ModKey::Win,
            _ => return None,
        })
    }
}

/// Modifiers only, e.g. `Ctrl+Alt` (for `Ctrl+Alt+1`, `Ctrl+Alt+2`, … PC jumps). The returned
/// hotkey's key is unused.
pub fn parse_modifiers(s: &str) -> Result<Hotkey, String> {
    let mut hk = Hotkey::parse(&format!("{s}+F1"))?;
    hk.key = KeyCode::kb(0);
    Ok(hk)
}

/// The digit 1–9 of a key on the main row or the number pad.
pub fn digit_of(code: KeyCode) -> Option<u8> {
    (1..=9u8).find(|&d| hid::digit(b'0' + d) == Some(code) || hid::keypad_digit(d) == Some(code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_variants() {
        let h = Hotkey::parse("Ctrl+Alt+Shift+F12").unwrap();
        assert!(h.ctrl && h.alt && h.shift && !h.win);
        assert_eq!(h.key, hid::F12);
        assert_eq!(Hotkey::parse("win + pause").unwrap().key, hid::PAUSE);
        assert_eq!(
            Hotkey::parse("cmd+option+k").unwrap().key,
            hid::letter(b'K').unwrap()
        );
        assert!(Hotkey::parse("cmd+option+k").unwrap().win);
        assert!(Hotkey::parse("F12").is_err());
        assert!(Hotkey::parse("Ctrl+A+B").is_err());
        assert!(Hotkey::parse("Ctrl+").is_err());
    }

    #[test]
    fn matching_requires_exact_modifiers() {
        let h = Hotkey::parse("Ctrl+Alt+Shift+F12").unwrap();
        let mut m = Modifiers::default();
        m.update(hid::LEFT_CTRL, true);
        m.update(hid::RIGHT_ALT, true);
        assert!(!m.matches(&h, hid::F12));
        m.update(hid::LEFT_SHIFT, true);
        assert!(m.matches(&h, hid::F12));
        assert!(!m.matches(&h, hid::function(11).unwrap()));
        m.update(hid::LEFT_META, true);
        assert!(!m.matches(&h, hid::F12), "extra modifier must not match");
        m.update(hid::LEFT_META, false);
        m.update(hid::LEFT_CTRL, false);
        assert!(!m.matches(&h, hid::F12));
    }
}
