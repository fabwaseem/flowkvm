//! Game controllers: read Xbox-compatible controllers (XInput) on the PC that shares, and play
//! their input on the controlled PC through virtual Xbox 360 controllers (the ViGEmBus driver,
//! which the user installs once; without it nothing happens).

use flowkvm_protocol::GamepadState;
use std::sync::mpsc;
use windows::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};

/// Every connected controller (up to four).
pub fn read_gamepads() -> Vec<GamepadState> {
    (0..4u32)
        .filter_map(|i| {
            let mut s = XINPUT_STATE::default();
            // SAFETY: valid out pointer.
            if unsafe { XInputGetState(i, &mut s) } != 0 {
                return None;
            }
            let g = s.Gamepad;
            Some(GamepadState {
                index: i as u8,
                buttons: g.wButtons.0,
                left_trigger: g.bLeftTrigger,
                right_trigger: g.bRightTrigger,
                lx: g.sThumbLX,
                ly: g.sThumbLY,
                rx: g.sThumbRX,
                ry: g.sThumbRY,
            })
        })
        .collect()
}

/// Virtual controllers, owned by one thread (the driver handles aren't shareable).
pub struct VirtualPads {
    tx: mpsc::Sender<Option<GamepadState>>,
}

impl VirtualPads {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<Option<GamepadState>>();
        let _ = std::thread::Builder::new()
            .name("flowkvm-gamepads".into())
            .spawn(move || {
                let mut pads: [Option<vigem_client::Xbox360Wired<vigem_client::Client>>; 4] =
                    Default::default();
                let mut warned = false;
                while let Ok(msg) = rx.recv() {
                    let Some(s) = msg else {
                        // Unplug everything (the session ended).
                        pads = Default::default();
                        continue;
                    };
                    let slot = &mut pads[(s.index as usize).min(3)];
                    if slot.is_none() {
                        match vigem_client::Client::connect().and_then(|c| {
                            let mut t = vigem_client::Xbox360Wired::new(
                                c,
                                vigem_client::TargetId::XBOX360_WIRED,
                            );
                            t.plugin()?;
                            t.wait_ready()?;
                            Ok(t)
                        }) {
                            Ok(t) => *slot = Some(t),
                            Err(e) => {
                                if !warned {
                                    eprintln!("virtual controller unavailable (ViGEmBus): {e:?}");
                                    warned = true;
                                }
                                continue;
                            }
                        }
                    }
                    if let Some(t) = slot.as_mut() {
                        let _ = t.update(&vigem_client::XGamepad {
                            buttons: vigem_client::XButtons { raw: s.buttons },
                            left_trigger: s.left_trigger,
                            right_trigger: s.right_trigger,
                            thumb_lx: s.lx,
                            thumb_ly: s.ly,
                            thumb_rx: s.rx,
                            thumb_ry: s.ry,
                        });
                    }
                }
            });
        Self { tx }
    }

    /// Play a controller state.
    pub fn update(&self, s: GamepadState) {
        let _ = self.tx.send(Some(s));
    }

    /// Unplug the virtual controllers.
    pub fn reset(&self) {
        let _ = self.tx.send(None);
    }
}

impl Default for VirtualPads {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether the virtual controller driver (ViGEmBus) is installed.
pub fn virtual_pads_available() -> bool {
    vigem_client::Client::connect().is_ok()
}
