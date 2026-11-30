//! Command line actions, for scripts, Stream Deck, AutoHotkey and Explorer's "Send to":
//!
//! ```text
//! FlowKVM --switch 2            jump to PC number 2 (as numbered left to right; 1 = leftmost)
//! FlowKVM --switch "Laptop"     jump to a connected PC by name ("this" = this PC)
//! FlowKVM --stay on|off|toggle  "Stay on this PC"
//! FlowKVM --wake "Laptop"       wake a sleeping paired PC (Wake-on-LAN)
//! FlowKVM --send <files...>     send files or folders to the connected PC(s)
//! FlowKVM --send-to "Laptop" <files...>
//! ```
//!
//! A running FlowKVM receives them through the single-instance plugin; the first launch runs
//! them itself.

use crate::AppState;
use flowkvm_core::EngineEvent;
use tauri::{AppHandle, Emitter, Manager};

/// Run the action in `args` (the full command line). Returns false when there is none.
pub(crate) fn run(app: &AppHandle, args: &[String]) -> bool {
    let Some(i) = args.iter().position(|a| {
        matches!(
            a.as_str(),
            "--switch" | "--stay" | "--wake" | "--send" | "--send-to"
        )
    }) else {
        return false;
    };
    let rest = &args[i + 1..];
    let Some(s) = app.try_state::<AppState>() else {
        return true;
    };
    let result = match args[i].as_str() {
        "--switch" => switch(&s, rest.first().map(String::as_str).unwrap_or("")),
        "--stay" => {
            let on = match rest.first().map(|v| v.to_ascii_lowercase()).as_deref() {
                Some("on") | Some("1") | Some("true") => true,
                Some("off") | Some("0") | Some("false") => false,
                _ => !s.engine.status().stay,
            };
            s.engine.set_stay(on);
            crate::refresh_tray(&s);
            Ok(())
        }
        "--wake" => find_peer(&s, rest.first().map(String::as_str).unwrap_or(""))
            .and_then(|id| s.engine.wake_pc(&id)),
        "--send" => send(app, &s, None, rest),
        "--send-to" => match rest.split_first() {
            Some((name, files)) => match find_connected(&s, name) {
                Ok(id) => send(app, &s, Some(id), files),
                Err(e) => Err(e),
            },
            None => Err("--send-to needs a PC name and files.".into()),
        },
        _ => Ok(()),
    };
    if let Err(message) = result {
        tracing::warn!(%message, "command line action failed");
        let _ = app.emit("engine-event", EngineEvent::Error { message });
    }
    true
}

pub(crate) fn switch(s: &AppState, target: &str) -> Result<(), String> {
    let st = s.engine.status();
    let t = target.trim();
    if t.eq_ignore_ascii_case("this") || t.eq_ignore_ascii_case("home") {
        return s.engine.switch_to("");
    }
    if let Ok(n) = t.parse::<usize>() {
        let id = st
            .switch_order
            .get(n.wrapping_sub(1))
            .ok_or_else(|| format!("There is no PC number {n}."))?;
        return s.engine.switch_to(id);
    }
    s.engine.switch_to(&find_connected(s, t)?)
}

/// A connected PC by name (case-insensitive) or hex id.
fn find_connected(s: &AppState, name: &str) -> Result<String, String> {
    let st = s.engine.status();
    st.sessions
        .iter()
        .find(|x| x.name.eq_ignore_ascii_case(name.trim()) || x.machine_id == name)
        .map(|x| x.machine_id.clone())
        .ok_or_else(|| format!("No connected PC is called \"{name}\"."))
}

/// A paired PC by name (case-insensitive) or hex id.
pub(crate) fn find_peer(s: &AppState, name: &str) -> Result<String, String> {
    let st = s.engine.status();
    st.peers
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(name.trim()) || p.machine_id == name)
        .map(|p| p.machine_id.clone())
        .ok_or_else(|| format!("No paired PC is called \"{name}\"."))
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
