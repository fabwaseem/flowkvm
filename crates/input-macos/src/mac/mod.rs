mod audio;
mod capture;
mod clipboard;
mod device;
mod display;
pub(crate) mod ffi;
mod gamepad;
mod inject;
mod system;
mod tap;

pub use audio::*;
pub use capture::*;
pub use clipboard::*;
pub use device::*;
pub use display::*;
pub use gamepad::*;
pub use inject::*;
pub use system::*;

/// Value placed in `kCGEventSourceUserData` of every event FlowKVM posts ("FKVM"), so the
/// capture tap never forwards our own injected input.
pub const FLOWKVM_USER_DATA: i64 = 0x464B_564D;
