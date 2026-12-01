//! What Explorer's "Send to" menu runs:
//!
//! ```text
//! FlowKVM --send <files...>     send files or folders to the connected PC(s)
//! ```
//!
//! A running FlowKVM receives them through the single-instance plugin; the first launch runs
//! them itself.

use crate::AppState;
use flowkvm_core::EngineEvent;
use tauri::{AppHandle, Emitter, Manager};

/// Run the action in `args` (the full command line). Returns false when there is none.
pub(crate) fn run(app: &AppHandle, args: &[String]) -> bool {
    let Some(i) = args.iter().position(|a| matches!(a.as_str(), "--send")) else {
        return false;
    };
    let rest = &args[i + 1..];
    let Some(s) = app.try_state::<AppState>() else {
        return true;
    };
    let result = match args[i].as_str() {
        "--send" => send(app, &s, None, rest),
        _ => Ok(()),
    };
    if let Err(message) = result {
        tracing::warn!(%message, "command line action failed");
        let _ = app.emit("engine-event", EngineEvent::Error { message });
    }
    true
}

fn send(app: &AppHandle, s: &AppState, to: Option<String>, files: &[String]) -> Result<(), String> {
    let paths: Vec<std::path::PathBuf> = files
        .iter()
        .filter(|f| !f.starts_with("--"))
        .map(std::path::PathBuf::from)
        .filter(|p| p.exists())
        .collect();
    if paths.is_empty() {
        return Err("Nothing to send: the files weren't found.".into());
    }
    let engine = s.engine.clone();
    let app = app.clone();
    // Folders are walked off the UI thread.
    std::thread::spawn(move || {
        if let Err(message) = engine.send_files(paths, to.as_deref()) {
            let _ = app.emit("engine-event", EngineEvent::Error { message });
        }
    });
    Ok(())
}
