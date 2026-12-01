//! Three- and four-finger touchpad gestures, for the PC that has the pointer.
//!
//! Windows handles these gestures itself (Task View, switching apps and desktops) and never
//! passes them to the input hooks. While the pointer is on another PC, FlowKVM reads the
//! precision touchpad's raw finger positions (Raw Input + the HID parser), recognises the
//! gesture, and sends the matching shortcut to the PC that has the pointer.

use std::collections::HashMap;
use std::time::Instant;
use windows::Win32::Devices::HumanInterfaceDevice::{
    HidP_GetCaps, HidP_GetUsageValue, HidP_GetUsages, HidP_GetValueCaps, HidP_Input, HIDP_CAPS,
    HIDP_VALUE_CAPS, PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM};
use windows::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, RegisterRawInputDevices, HRAWINPUT, RAWINPUTDEVICE,
    RAWINPUTHEADER, RIDEV_INPUTSINK, RIDI_PREPARSEDDATA, RID_INPUT, RIM_TYPEHID,
};

/// What the fingers did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    Up(u8),
    Down(u8),
    Left(u8),
    Right(u8),
    Tap(u8),
}

/// Listen to precision touchpads (digitizer page, touch pad usage) on `hwnd`, even when
/// another window has the focus.
pub fn register(hwnd: HWND) -> bool {
    let dev = RAWINPUTDEVICE {
        usUsagePage: 0x0D,
        usUsage: 0x05,
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: hwnd,
    };
    // SAFETY: one valid descriptor with its size.
    unsafe { RegisterRawInputDevices(&[dev], std::mem::size_of::<RAWINPUTDEVICE>() as u32).is_ok() }
}

/// A touchpad's report layout: where each finger's tip switch, X and Y are.
struct Pad {
    preparsed: Vec<u8>,
    /// Link collections holding a finger's X (and Y).
    fingers: Vec<u16>,
    x_max: f32,
    y_max: f32,
}

impl Pad {
    fn load(dev: HANDLE) -> Option<Self> {
        // SAFETY: two-call size pattern with buffers of the size Windows asks for.
        unsafe {
            let mut size = 0u32;
            GetRawInputDeviceInfoW(dev, RIDI_PREPARSEDDATA, None, &mut size);
            if size == 0 {
                return None;
            }
            let mut preparsed = vec![0u8; size as usize];
            if GetRawInputDeviceInfoW(
                dev,
                RIDI_PREPARSEDDATA,
                Some(preparsed.as_mut_ptr() as *mut _),
                &mut size,
            ) == u32::MAX
            {
                return None;
            }
            let pp = PHIDP_PREPARSED_DATA(preparsed.as_ptr() as isize);
            let mut caps = HIDP_CAPS::default();
            if HidP_GetCaps(pp, &mut caps).is_err() {
                return None;
            }
            let mut n = caps.NumberInputValueCaps;
            let mut vcaps = vec![HIDP_VALUE_CAPS::default(); n as usize];
            if HidP_GetValueCaps(HidP_Input, vcaps.as_mut_ptr(), &mut n, pp).is_err() {
                return None;
            }
            let (mut fingers, mut x_max, mut y_max) = (Vec::new(), 1.0f32, 1.0f32);
            for v in &vcaps[..n as usize] {
                if v.UsagePage != 0x01 || v.IsRange.as_bool() {
                    continue;
                }
                match v.Anonymous.NotRange.Usage {
                    0x30 => {
                        if !fingers.contains(&v.LinkCollection) {
                            fingers.push(v.LinkCollection);
                        }
                        x_max = x_max.max(v.LogicalMax as f32);
                    }
                    0x31 => y_max = y_max.max(v.LogicalMax as f32),
                    _ => {}
                }
            }
            (!fingers.is_empty()).then_some(Self {
                preparsed,
                fingers,
                x_max,
                y_max,
            })
        }
    }

    /// (fingers on the pad, centre of the touching fingers 0..1) for one report.
    fn read(&self, report: &mut [u8]) -> (u32, Option<(f32, f32)>) {
        let pp = PHIDP_PREPARSED_DATA(self.preparsed.as_ptr() as isize);
        // SAFETY: the report and parser data belong together; outputs are local.
        unsafe {
            let mut count = 0u32;
            let _ = HidP_GetUsageValue(HidP_Input, 0x0D, 0, 0x54, &mut count, pp, report);
            let (mut sx, mut sy, mut n) = (0f32, 0f32, 0u32);
            for &lc in &self.fingers {
                let mut usages = [0u16; 16];
                let mut len = usages.len() as u32;
                let tip = HidP_GetUsages(
                    HidP_Input,
                    0x0D,
                    lc,
                    usages.as_mut_ptr(),
                    &mut len,
                    pp,
                    report,
                )
                .is_ok()
                    && usages[..len as usize].contains(&0x42);
                if !tip {
                    continue;
                }
                let (mut x, mut y) = (0u32, 0u32);
                if HidP_GetUsageValue(HidP_Input, 0x01, lc, 0x30, &mut x, pp, report).is_ok()
                    && HidP_GetUsageValue(HidP_Input, 0x01, lc, 0x31, &mut y, pp, report).is_ok()
                {
                    sx += x as f32 / self.x_max;
                    sy += y as f32 / self.y_max;
                    n += 1;
                }
            }
            (count, (n > 0).then(|| (sx / n as f32, sy / n as f32)))
        }
    }
}

/// Recognises gestures from touchpad reports.
#[derive(Default)]
pub struct Gestures {
    pads: HashMap<isize, Option<Pad>>,
    /// The gesture being made: (start centre, most fingers, started, already sent).
    current: Option<((f32, f32), u8, Instant, bool)>,
    last_centre: (f32, f32),
    /// Fingers on the pad in the current frame (reports without a count belong to it).
    fingers: u32,
}

/// How far (share of the pad) fingers move before a swipe counts.
const SWIPE: f32 = 0.12;

impl Gestures {
    /// Handle a WM_INPUT message. A recognised gesture is returned once.
    pub fn on_input(&mut self, lparam: LPARAM) -> Option<Gesture> {
        // SAFETY: two-call size pattern; the buffer outlives the parsed report slice.
        let (dev, mut report) = unsafe {
            let h = HRAWINPUT(lparam.0 as *mut _);
            let hdr = std::mem::size_of::<RAWINPUTHEADER>() as u32;
            let mut size = 0u32;
            GetRawInputData(h, RID_INPUT, None, &mut size, hdr);
            if size == 0 || size > 64 * 1024 {
                return None;
            }
            let mut buf = vec![0u8; size as usize];
            if GetRawInputData(
                h,
                RID_INPUT,
                Some(buf.as_mut_ptr() as *mut _),
                &mut size,
                hdr,
            ) == u32::MAX
            {
                return None;
            }
            let header = &*(buf.as_ptr() as *const RAWINPUTHEADER);
            if header.dwType != RIM_TYPEHID.0 {
                return None;
            }
            // RAWHID: dwSizeHid, dwCount, then the reports.
            let off = hdr as usize;
            let size_hid = u32::from_le_bytes(buf.get(off..off + 4)?.try_into().ok()?) as usize;
            let count = u32::from_le_bytes(buf.get(off + 4..off + 8)?.try_into().ok()?) as usize;
            let data = buf.get(off + 8..off + 8 + size_hid * count)?.to_vec();
            (header.hDevice, data.get(..size_hid)?.to_vec())
        };
        let pad = self
            .pads
            .entry(dev.0 as isize)
            .or_insert_with(|| Pad::load(dev))
            .as_ref()?;
        let (count, centre) = pad.read(&mut report);
        if count > 0 {
            self.fingers = count;
        }
        if let Some(c) = centre {
            self.last_centre = c;
        }
        self.step(self.fingers, centre)
    }

    /// The state machine, from fingers on the pad and the centre of the touching ones.
    fn step(&mut self, fingers: u32, centre: Option<(f32, f32)>) -> Option<Gesture> {
        if centre.is_none() && fingers <= 1 {
            // All fingers lifted: a quick touch without moving was a tap.
            let ended = self.current.take();
            self.fingers = 0;
            if let Some((start, most, t0, sent)) = ended {
                let (dx, dy) = (self.last_centre.0 - start.0, self.last_centre.1 - start.1);
                if !sent && t0.elapsed().as_millis() < 300 && dx.abs() < 0.03 && dy.abs() < 0.03 {
                    return Some(Gesture::Tap(most));
                }
            }
            return None;
        }
        let c = centre?;
        if fingers >= 3 {
            match &mut self.current {
                None => self.current = Some((c, fingers.min(4) as u8, Instant::now(), false)),
                Some((start, most, _, sent)) => {
                    *most = (*most).max(fingers.min(4) as u8);
                    if !*sent {
                        let (dx, dy) = (c.0 - start.0, c.1 - start.1);
                        if dx.abs().max(dy.abs()) > SWIPE {
                            *sent = true;
                            let f = *most;
                            return Some(if dx.abs() > dy.abs() {
                                if dx > 0.0 {
                                    Gesture::Right(f)
                                } else {
                                    Gesture::Left(f)
                                }
                            } else if dy > 0.0 {
                                Gesture::Down(f)
                            } else {
                                Gesture::Up(f)
                            });
                        }
                    }
                }
            }
        }
        None
    }
}

/// The keys Windows' own gesture does, to send to the PC that has the pointer (HID codes).
pub fn gesture_keys(g: Gesture) -> &'static [u16] {
    // Win = 0xE3, Ctrl = 0xE0, Alt = 0xE2, Tab = 0x2B, Left = 0x50, Right = 0x4F,
    // D = 0x07, S = 0x16, N = 0x11.
    match g {
        Gesture::Up(_) => &[0xE3, 0x2B],          // Task View
        Gesture::Down(_) => &[0xE3, 0x07],        // show the desktop
        Gesture::Left(3) => &[0xE2, 0xE1, 0x2B],  // previous app
        Gesture::Right(3) => &[0xE2, 0x2B],       // next app
        Gesture::Left(_) => &[0xE0, 0xE3, 0x50],  // previous desktop
        Gesture::Right(_) => &[0xE0, 0xE3, 0x4F], // next desktop
        Gesture::Tap(3) => &[0xE3, 0x16],         // search
        Gesture::Tap(_) => &[0xE3, 0x11],         // notifications
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swipes_and_taps_are_recognised() {
        let mut g = Gestures::default();
        assert_eq!(g.step(3, Some((0.5, 0.5))), None);
        assert_eq!(g.step(3, Some((0.5, 0.45))), None);
        assert_eq!(g.step(3, Some((0.5, 0.3))), Some(Gesture::Up(3)));
        assert_eq!(g.step(3, Some((0.5, 0.1))), None, "once per gesture");
        g.last_centre = (0.5, 0.1);
        assert_eq!(g.step(0, None), None);

        assert_eq!(g.step(4, Some((0.5, 0.5))), None);
        assert_eq!(g.step(4, Some((0.7, 0.5))), Some(Gesture::Right(4)));
        g.step(0, None);

        assert_eq!(g.step(3, Some((0.5, 0.5))), None);
        g.last_centre = (0.5, 0.5);
        assert_eq!(g.step(0, None), Some(Gesture::Tap(3)));
        // Two fingers never make a gesture (that's scrolling).
        assert_eq!(g.step(2, Some((0.5, 0.5))), None);
        assert_eq!(g.step(2, Some((0.5, 0.1))), None);
    }

    #[test]
    fn gestures_map_to_windows_shortcuts() {
        assert_eq!(gesture_keys(Gesture::Up(3)), &[0xE3, 0x2B]);
        assert_eq!(gesture_keys(Gesture::Left(4)), &[0xE0, 0xE3, 0x50]);
    }
}
