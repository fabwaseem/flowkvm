mod audio;
mod capture;
mod clipboard;
mod device;
mod display;
mod gamepad;
mod inject;
pub mod shell;
mod system;
pub(crate) mod uinput;
mod wayland;
mod x11;

pub use audio::*;
pub use capture::*;
pub use clipboard::*;
pub use device::*;
pub use display::*;
pub use gamepad::*;
pub use inject::*;
pub use system::*;

/// Which session the desktop runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session {
    X11,
    Wayland,
    /// No graphical session detected (or an unknown one).
    Other,
}

pub fn session() -> Session {
    let ty = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    if ty == "wayland" || std::env::var_os("WAYLAND_DISPLAY").is_some() && ty != "x11" {
        Session::Wayland
    } else if std::env::var_os("DISPLAY").is_some() {
        Session::X11
    } else {
        Session::Other
    }
}
