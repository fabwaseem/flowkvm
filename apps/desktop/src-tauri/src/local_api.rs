//! Local API for scripts, Stream Deck plugins and AutoHotkey: a tiny HTTP server on
//! 127.0.0.1 (never on the network). Every request needs the token from `api-token` in the
//! data folder, as `Authorization: Bearer <token>` or `?token=<token>`.
//!
//! ```text
//! GET  /status                 who has the pointer, the PCs and their numbers, Stay on this PC
//! POST /switch/<n|name|this>   move the pointer to a PC
//! POST /stay/<on|off|toggle>   Stay on this PC
//! POST /wake/<name>            wake a sleeping paired PC
//!
//! The POST requests also work as GET (Stream Deck "Website" actions, a browser).
//! ```

use crate::AppState;
use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

static GENERATION: AtomicU64 = AtomicU64::new(0);

/// The token, created once.
pub(crate) fn token(dir: &std::path::Path) -> Option<String> {
    let p = dir.join("api-token");
    if let Ok(t) = std::fs::read_to_string(&p) {
        let t = t.trim().to_string();
        if t.len() >= 32 {
            return Some(t);
        }
    }
    let t = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    std::fs::write(&p, &t).ok()?;
    Some(t)
}

/// Make a new token (scripts using the old one must be updated).
pub(crate) fn new_token(dir: &std::path::Path) -> Option<String> {
    let _ = std::fs::remove_file(dir.join("api-token"));
    token(dir)
}

/// Start or stop the server to match the settings.
pub(crate) fn sync(app: &AppHandle) {
    let gen = GENERATION.fetch_add(1, Relaxed) + 1;
    let Some(s) = app.try_state::<AppState>() else {
        return;
    };
    let cfg = s.engine.config();
    if !cfg.app.local_api {
        return; // a running server notices the new generation and stops
    }
    let dir = std::path::PathBuf::from(s.engine.status().config_dir);
    let Some(_) = token(&dir) else {
        tracing::warn!("local API: can't write the token");
        return;
    };
    let port = cfg.app.local_api_port;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // The previous server (settings just changed) lets go of the port within a second.
        let mut tries = 0;
        let listener = loop {
            match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
                Ok(l) => break l,
                Err(_) if tries < 8 => {
                    tries += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                    if GENERATION.load(Relaxed) != gen {
                        return;
                    }
                }
                Err(e) => {
                    tracing::warn!(port, error = %e, "local API can't listen");
                    return;
                }
            }
        };
        tracing::info!(port, "local API listening on 127.0.0.1");
        loop {
            let accepted =
                tokio::time::timeout(std::time::Duration::from_secs(1), listener.accept()).await;
            if GENERATION.load(Relaxed) != gen {
                break;
            }
            let Ok(Ok((stream, _))) = accepted else {
                continue;
            };
            let (app, dir) = (app.clone(), dir.clone());
            tauri::async_runtime::spawn(async move {
                // The token as it is now (Settings can make a new one while this runs).
                let tok = token(&dir).unwrap_or_default();
                let _ = handle(stream, &app, &tok).await;
            });
        }
        tracing::info!("local API stopped");
    });
}

async fn handle(mut s: tokio::net::TcpStream, app: &AppHandle, tok: &str) -> std::io::Result<()> {
    let mut buf = vec![0u8; 8192];
    let n = tokio::time::timeout(std::time::Duration::from_secs(5), s.read(&mut buf))
        .await
        .map_err(|_| std::io::Error::other("timeout"))??;
    let req = String::from_utf8_lossy(&buf[..n]);
    let mut lines = req.lines();
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let header_ok = lines.any(|l| {
        l.to_ascii_lowercase().starts_with("authorization:")
            && l.split_once(':').is_some_and(|(_, v)| {
                v.trim()
                    .strip_prefix("Bearer ")
                    .is_some_and(|t| t.trim() == tok)
            })
    });
    let query_ok = query.split('&').any(|kv| kv == format!("token={tok}"));
    let (code, body) = if !(header_ok || query_ok) {
        (
            401,
            json!({ "error": "missing or wrong token (see api-token in the data folder)" }),
        )
    } else {
        route(app, method, &percent_decode(path))
    };
    let body = body.to_string();
    let reason = match code {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        _ => "Error",
    };
    let resp = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    s.write_all(resp.as_bytes()).await
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn route(app: &AppHandle, method: &str, path: &str) -> (u16, serde_json::Value) {
    let Some(s) = app.try_state::<AppState>() else {
        return (500, json!({ "error": "starting" }));
    };
    let segs: Vec<&str> = path.trim_matches('/').splitn(2, '/').collect();
    let ok = |r: Result<(), String>| match r {
        Ok(()) => (200, json!({ "ok": true })),
        Err(e) => (400, json!({ "error": e })),
    };
    match (method, segs.as_slice()) {
        ("GET", ["status"]) => {
            let st = s.engine.status();
            let names: std::collections::HashMap<&str, &str> = st
                .sessions
                .iter()
                .map(|x| (x.machine_id.as_str(), x.name.as_str()))
                .collect();
            let pcs: Vec<_> = st
                .switch_order
                .iter()
                .enumerate()
                .map(|(i, id)| {
                    json!({
                        "number": i + 1,
                        "id": id,
                        "name": if id.is_empty() { st.machine_name.as_str() } else { names.get(id.as_str()).copied().unwrap_or("") },
                        "this_pc": id.is_empty(),
                    })
                })
                .collect();
            (
                200,
                json!({
                    "pc": st.machine_name,
                    "role": st.role,
                    "pointer_on": if st.control_is_local { st.machine_name.clone() } else { st.control_owner.clone() },
                    "stay": st.stay,
                    "connected": st.sessions.iter().map(|x| x.name.clone()).collect::<Vec<_>>(),
                    "pcs": pcs,
                }),
            )
        }
        ("POST" | "GET", ["switch", target]) => ok(crate::cli::switch(&s, target)),
        ("POST" | "GET", ["stay", v]) => {
            let on = match *v {
                "on" => true,
                "off" => false,
                _ => !s.engine.status().stay,
            };
            s.engine.set_stay(on);
            crate::refresh_tray(&s);
            (200, json!({ "ok": true, "stay": on }))
        }
        ("POST" | "GET", ["wake", name]) => {
            ok(crate::cli::find_peer(&s, name).and_then(|id| s.engine.wake_pc(&id)))
        }
        _ => (404, json!({ "error": "unknown request" })),
    }
}
