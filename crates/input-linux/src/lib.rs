//! Linux input and system integration for FlowKVM.
//!
//! Exposes the same functions as `flowkvm-input-windows` so the engine wires every OS the same
//! way. Backends are chosen by probing, never by desktop name:
//!
//! * **X11** (`DISPLAY` set and the session isn't Wayland): XTest injection with exact pointer
//!   positions, RandR monitors, XKB lock state, pointer warping.
//! * **uinput** (Wayland or no X server): a virtual keyboard + absolute pointer created through
//!   `/dev/uinput`, which every compositor treats like real hardware. Needs write access to
//!   `/dev/uinput` (the packages install a udev rule for it).
//!
//! Coordinates are pixels of the X screen (or of the monitor bounds the compositor reports).

pub use flowkvm_input_windows::{
    ClipLimits, ClipboardContent, HookHandler, HookStats, InputDeviceInfo, MachineInfo,
    PowerStatus, ProcessSample, RawKey, RawMouse, SysEvent,
};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[derive(Debug, thiserror::Error)]
pub enum LinuxError {
    #[error("{0}")]
    Failed(String),
    #[error("thread failed to start")]
    ThreadStart,
}

pub type LinuxResult<T> = Result<T, LinuxError>;
