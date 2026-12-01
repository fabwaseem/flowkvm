//! Windows-specific input and system integration for FlowKVM.
//!
//! Everything in this crate is `cfg(windows)`; on other platforms only the portable type
//! definitions compile so the rest of the workspace can be type-checked anywhere.

pub mod audio_convert;
pub mod dib;
mod types;
pub use types::*;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;

#[derive(Debug, thiserror::Error)]
pub enum WinError {
    #[error("windows api {api} failed: {message}")]
    Api { api: &'static str, message: String },
    #[error("unsupported on this platform")]
    Unsupported,
    #[error("thread failed to start")]
    ThreadStart,
}

pub type WinResult<T> = Result<T, WinError>;

#[cfg(windows)]
pub(crate) fn api_err(api: &'static str, e: windows::core::Error) -> WinError {
    WinError::Api {
        api,
        message: e.message().to_string(),
    }
}
