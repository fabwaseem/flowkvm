//! FlowKVM engine.
//!
//! The engine is independent of any UI: it owns a small tokio runtime, the hook thread
//! (host) or injector thread (client), and exposes [`engine::Engine`] for the desktop app,
//! the headless daemon and tests.

pub mod bundle;
#[cfg(any(windows, target_os = "macos"))]
pub mod cam;
pub mod client;
pub mod config;
pub mod engine;
pub mod harness;
pub mod host;
pub mod hotkey;
pub mod injector;
pub mod logging;
#[cfg(any(windows, target_os = "macos"))]
pub mod mic;
pub mod nearby;
pub mod permissions;
pub mod platform;
pub mod router;
pub mod screenview;
pub mod session;
pub mod status;
pub mod store;
pub mod sync;
pub mod transfer;
pub mod wake;

#[cfg(test)]
mod loopback_tests;

pub use config::Config;
pub use engine::{DiagnosticsSnapshot, Engine, EngineOptions, PlacementUpdate, StatusSnapshot};
pub use status::{ConnState, EngineEvent};
