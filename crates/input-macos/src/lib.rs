//! macOS input and system integration for FlowKVM.
//!
//! Exposes the same functions as `flowkvm-input-windows` (monitors, injection, capture thread,
//! clipboard, system events) so the engine wires every OS the same way. Everything here is
//! `cfg(target_os = "macos")`; on other systems the crate is empty.
//!
//! Coordinates are macOS **points** in the global display space (origin at the top-left of the
//! main display, y down), the space `CGEventPost` and `CGWarpMouseCursorPosition` use. Each
//! monitor reports `dpi = 96 × backing scale`, so a Retina screen is 192.

pub use flowkvm_input_windows::{
    ClipLimits, ClipboardContent, HookHandler, HookStats, InputDeviceInfo, MachineInfo,
    PowerStatus, ProcessSample, RawKey, RawMouse, SysEvent,
};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::*;

#[derive(Debug, thiserror::Error)]
pub enum MacError {
    #[error("{0}")]
    Failed(String),
    #[error("thread failed to start")]
    ThreadStart,
}

pub type MacResult<T> = Result<T, MacError>;
