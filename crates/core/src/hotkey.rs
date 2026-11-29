//! Emergency hotkey parsing and matching. Matching runs inside the keyboard hook, so it uses a
//! fixed-size modifier tracker fed by every key event (including suppressed ones).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub vk: u16,
}

const VK_SHIFT: u16 = 0x10;
const VK_CONTROL: u16 = 0x11;
const VK_MENU: u16 = 0x12;
const VK_LSHIFT: u16 = 0xA0;
const VK_RSHIFT: u16 = 0xA1;
const VK_LCONTROL: u16 = 0xA2;
const VK_RCONTROL: u16 = 0xA3;
const VK_LMENU: u16 = 0xA4;
const VK_RMENU: u16 = 0xA5;
const VK_LWIN: u16 = 0x5B;
const VK_RWIN: u16 = 0x5C;

fn key_name_to_vk(name: &str) -> Option<u16> {
    let n = name.to_ascii_uppercase();
    if n.len() == 1 {
        let c = n.as_bytes()[0];
        if c.is_ascii_alphanumeric() {
            return Some(c as u16);
        }
    }
    if let Some(num) = n.strip_prefix('F') {
        if let Ok(i) = num.parse::<u16>() {
            if (1..=24).contains(&i) {
                return Some(0x70 + i - 1);
            }
        }
    }
    Some(match n.as_str() {
        "ESC" | "ESCAPE" => 0x1B,
        "PAUSE" | "BREAK" => 0x13,
        "SCROLLLOCK" | "SCROLL" => 0x91,
        "INSERT" | "INS" => 0x2D,
        "DELETE" | "DEL" => 0x2E,
        "HOME" => 0x24,
        "END" => 0x23,
        "PAGEUP" | "PGUP" => 0x21,
        "PAGEDOWN" | "PGDN" => 0x22,
        "SPACE" => 0x20,
        "BACKSPACE" => 0x08,
        "TAB" => 0x09,
        "ENTER" | "RETURN" => 0x0D,
        "PRINTSCREEN" | "PRTSC" => 0x2C,
        "LEFT" => 0x25,
        "UP" => 0x26,
        "RIGHT" => 0x27,
        "DOWN" => 0x28,
        _ => return None,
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
            vk: 0,
        };
        for part in s.split('+').map(|p| p.trim()).filter(|p| !p.is_empty()) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => hk.ctrl = true,
                "alt" => hk.alt = true,
                "shift" => hk.shift = true,
                "win" | "super" | "meta" => hk.win = true,
                _ => {
                    if hk.vk != 0 {
                        return Err(format!("hotkey '{s}' has more than one key"));
                    }
                    hk.vk = key_name_to_vk(part)
                        .ok_or_else(|| format!("unknown key '{part}' in hotkey"))?;
                }
            }
        }
        if hk.vk == 0 {
            return Err(format!("hotkey '{s}' has no key"));
        }
        if !(hk.ctrl || hk.alt || hk.shift || hk.win) {
            return Err(format!("hotkey '{s}' needs at least one modifier"));
        }
        Ok(hk)
    }
}

/// Physical modifier state tracked from hook events.
#[derive(Debug, Default, Clone, Copy)]
pub struct Modifiers {
    lctrl: bool,
    rctrl: bool,
    lalt: bool,
    ralt: bool,
    lshift: bool,
    rshift: bool,
    lwin: bool,
    rwin: bool,
}

impl Modifiers {
    /// Update from a key event. LL hooks report left/right specific VKs.
    pub fn update(&mut self, vk: u16, extended: bool, down: bool) {
        match vk {
            VK_LCONTROL => self.lctrl = down,
            VK_RCONTROL => self.rctrl = down,
            VK_CONTROL => {
                if extended {
                    self.rctrl = down
                } else {
                    self.lctrl = down
                }
            }
            VK_LMENU => self.lalt = down,
            VK_RMENU => self.ralt = down,
            VK_MENU => {
                if extended {
                    self.ralt = down
                } else {
                    self.lalt = down
                }
            }
            VK_LSHIFT => self.lshift = down,
            VK_RSHIFT => self.rshift = down,
            VK_SHIFT => self.lshift = down,
            VK_LWIN => self.lwin = down,
            VK_RWIN => self.rwin = down,
            _ => {}
        }
    }

    pub fn matches(&self, hk: &Hotkey, vk: u16) -> bool {
        vk == hk.vk
            && (self.lctrl || self.rctrl) == hk.ctrl
            && (self.lalt || self.ralt) == hk.alt
            && (self.lshift || self.rshift) == hk.shift
            && (self.lwin || self.rwin) == hk.win
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_variants() {
        let h = Hotkey::parse("Ctrl+Alt+Shift+F12").unwrap();
        assert!(h.ctrl && h.alt && h.shift && !h.win);
        assert_eq!(h.vk, 0x7B);
        assert_eq!(Hotkey::parse("win + pause").unwrap().vk, 0x13);
        assert_eq!(Hotkey::parse("ctrl+k").unwrap().vk, b'K' as u16);
        assert!(Hotkey::parse("F12").is_err());
        assert!(Hotkey::parse("Ctrl+A+B").is_err());
        assert!(Hotkey::parse("Ctrl+").is_err());
    }

    #[test]
    fn matching_requires_exact_modifiers() {
        let h = Hotkey::parse("Ctrl+Alt+Shift+F12").unwrap();
        let mut m = Modifiers::default();
        m.update(VK_LCONTROL, false, true);
        m.update(VK_RMENU, true, true);
        assert!(!m.matches(&h, 0x7B));
        m.update(VK_LSHIFT, false, true);
        assert!(m.matches(&h, 0x7B));
        assert!(!m.matches(&h, 0x7A));
        m.update(VK_LWIN, false, true);
        assert!(!m.matches(&h, 0x7B), "extra modifier must not match");
        m.update(VK_LWIN, false, false);
        m.update(VK_LCONTROL, false, false);
        assert!(!m.matches(&h, 0x7B));
    }
}
