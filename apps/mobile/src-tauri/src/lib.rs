//! FlowKVM Remote: the phone app.
//!
//! It talks to a PC's phone remote (Settings → Phone remote on the PC) over the local
//! network, with the same messages as the browser page the PC serves: a touchpad, a keyboard
//! and a PC switcher for whichever PC has the pointer.
//!
//! The connection is made here in Rust, not in the web view: phones' web views refuse
//! unencrypted connections from an app page, but the PC's remote is plain HTTP on the local
//! network (protected by its PIN).

use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

#[derive(Default)]
struct Remote {
    /// Messages for the connected PC.
    tx: Mutex<Option<mpsc::Sender<String>>>,
    /// Bumped by every connect/disconnect: an older connection stops.
    generation: AtomicU64,
}

#[derive(Clone, Serialize)]
struct StateEvent {
    /// "connecting", "connected", "disconnected" or "error".
    state: &'static str,
    detail: String,
}

fn emit_state(app: &AppHandle, state: &'static str, detail: impl Into<String>) {
    let _ = app.emit(
        "remote-state",
        StateEvent {
            state,
            detail: detail.into(),
        },
    );
}

/// "192.168.1.20:47812", "http://192.168.1.20:47812/" or "192.168.1.20" → "host:port".
fn host_port(addr: &str) -> String {
    let a = addr.trim();
    let a = a
        .strip_prefix("http://")
        .or_else(|| a.strip_prefix("ws://"))
        .unwrap_or(a);
    let a = a.split('/').next().unwrap_or(a);
    if a.rsplit_once(':').is_some_and(|(_, p)| p.parse::<u16>().is_ok()) {
        a.to_string()
    } else {
        format!("{a}:47812")
    }
}

fn pin_ok(pin: &str) -> bool {
    pin.len() == 6 && pin.bytes().all(|b| b.is_ascii_digit())
}

/// Ask the PC whether the PIN is right: Ok, or what is wrong.
async fn check_pin(hp: &str, pin: &str) -> Result<(), String> {
    let mut s = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(hp))
        .await
        .map_err(|_| "The PC didn't answer. Is it on the same Wi-Fi, with Phone remote on?".to_string())?
        .map_err(|_| "Can't reach the PC. Is it on the same Wi-Fi, with Phone remote on?".to_string())?;
    s.write_all(format!("GET /check?pin={pin} HTTP/1.1\r\nHost: {hp}\r\nConnection: close\r\n\r\n").as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    let mut head = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(5), s.read_to_end(&mut head)).await;
    let head = String::from_utf8_lossy(&head);
    let code = head.split_whitespace().nth(1).unwrap_or("");
    match code {
        "204" | "200" => Ok(()),
        "401" => Err("That PIN isn't right. Check it on the PC under Settings → Phone remote.".into()),
        "429" => Err("Too many wrong PINs. Wait five minutes and try again.".into()),
        "404" => Err("That PC's FlowKVM is too old for the app. Update it to 0.8 or later.".into()),
        _ => Err("The PC gave an unexpected answer.".into()),
    }
}

/// A random-enough value for the WebSocket key and masks (not a secret).
fn noise() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    );
    h.finish()
}

/// A client frame (always masked).
fn client_frame(op: u8, data: &[u8]) -> Vec<u8> {
    let mut f = vec![0x80 | op];
    match data.len() {
        n if n < 126 => f.push(0x80 | n as u8),
        n if n <= u16::MAX as usize => {
            f.push(0x80 | 126);
            f.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            f.push(0x80 | 127);
            f.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    let mask = (noise() as u32).to_be_bytes();
    f.extend_from_slice(&mask);
    f.extend(data.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    f
}

/// Read one server frame. `None` at the end of the stream.
async fn read_frame<R: AsyncReadExt + Unpin>(r: &mut R) -> std::io::Result<Option<(u8, Vec<u8>)>> {
    let mut h = [0u8; 2];
    if r.read_exact(&mut h).await.is_err() {
        return Ok(None);
    }
    let op = h[0] & 0x0F;
    let mut len = (h[1] & 0x7F) as u64;
    if len == 126 {
        let mut b = [0u8; 2];
        r.read_exact(&mut b).await?;
        len = u16::from_be_bytes(b) as u64;
    } else if len == 127 {
        let mut b = [0u8; 8];
        r.read_exact(&mut b).await?;
        len = u64::from_be_bytes(b);
    }
    if len > 256 * 1024 {
        return Err(std::io::Error::other("frame too large"));
    }
    let mut data = vec![0u8; len as usize];
    r.read_exact(&mut data).await?;
    Ok(Some((op, data)))
}

/// Open the WebSocket. Returns the stream after the upgrade.
async fn open(hp: &str, pin: &str) -> Result<TcpStream, String> {
    let mut s = TcpStream::connect(hp).await.map_err(|e| e.to_string())?;
    let _ = s.set_nodelay(true);
    use base64::Engine;
    let key = base64::engine::general_purpose::STANDARD.encode(noise().to_be_bytes().repeat(2));
    s.write_all(
        format!(
            "GET /ws?pin={pin} HTTP/1.1\r\nHost: {hp}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        )
        .as_bytes(),
    )
    .await
    .map_err(|e| e.to_string())?;
    // The answer's head, byte by byte so nothing after it is lost.
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 4096 || s.read(&mut b).await.map_err(|e| e.to_string())? == 0 {
            return Err("The PC closed the connection.".into());
        }
        head.push(b[0]);
    }
    let head = String::from_utf8_lossy(&head);
    if head.split_whitespace().nth(1) != Some("101") {
        return Err("The PC refused the connection.".into());
    }
    Ok(s)
}

/// Connect to a PC's phone remote. Events: "remote-state" (connection) and "remote-status"
/// (the PC's JSON: who has the pointer, the PCs to switch to).
#[tauri::command]
async fn connect(app: AppHandle, remote: State<'_, Remote>, addr: String, pin: String) -> Result<(), String> {
    if !pin_ok(&pin) {
        return Err("The PIN has 6 digits.".into());
    }
    let hp = host_port(&addr);
    let generation = remote.generation.fetch_add(1, Relaxed) + 1;
    emit_state(&app, "connecting", &hp);
    check_pin(&hp, &pin).await?;
    let (tx, mut rx) = mpsc::channel::<String>(256);
    *remote.tx.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    let current = move |app: &AppHandle| {
        app.try_state::<Remote>()
            .is_some_and(|r| r.generation.load(Relaxed) == generation)
    };
    use tauri::Manager;
    tauri::async_runtime::spawn(async move {
        // Reconnect while this connection is the current one (Wi-Fi hiccups, PC restarts).
        while current(&app) {
            let s = match open(&hp, &pin).await {
                Ok(s) => s,
                Err(e) => {
                    emit_state(&app, "error", e);
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    continue;
                }
            };
            emit_state(&app, "connected", &hp);
            let (mut r, mut w) = s.into_split();
            let app2 = app.clone();
            let reader = async move {
                while let Ok(Some((op, data))) = read_frame(&mut r).await {
                    match op {
                        1 => {
                            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&data) {
                                let _ = app2.emit("remote-status", v);
                            }
                        }
                        8 => break,
                        _ => {}
                    }
                }
            };
            let writer = async {
                let mut ping = tokio::time::interval(Duration::from_secs(10));
                loop {
                    tokio::select! {
                        m = rx.recv() => match m {
                            Some(m) => {
                                if w.write_all(&client_frame(1, m.as_bytes())).await.is_err() {
                                    break;
                                }
                            }
                            None => break,
                        },
                        _ = ping.tick() => {
                            if !current(&app) || w.write_all(&client_frame(9, b"")).await.is_err() {
                                break;
                            }
                        }
                    }
                }
                let _ = w.write_all(&client_frame(8, b"")).await;
            };
            tokio::select! {
                _ = reader => {}
                _ = writer => {}
            }
            if !current(&app) {
                break;
            }
            emit_state(&app, "disconnected", "Reconnecting…");
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
    Ok(())
}

/// Send one message to the PC (the JSON the PC's remote understands).
#[tauri::command]
fn send(remote: State<'_, Remote>, msg: serde_json::Value) {
    if let Some(tx) = remote.tx.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        let _ = tx.try_send(msg.to_string());
    }
}

#[tauri::command]
fn disconnect(app: AppHandle, remote: State<'_, Remote>) {
    remote.generation.fetch_add(1, Relaxed);
    *remote.tx.lock().unwrap_or_else(|e| e.into_inner()) = None;
    emit_state(&app, "disconnected", "");
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(Remote::default())
        .invoke_handler(tauri::generate_handler![connect, send, disconnect])
        .run(tauri::generate_context!())
        .expect("error while running FlowKVM Remote");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_normalised() {
        assert_eq!(host_port("http://10.0.0.2:47812/"), "10.0.0.2:47812");
        assert_eq!(host_port("10.0.0.2"), "10.0.0.2:47812");
        assert_eq!(host_port("desk.local:9000"), "desk.local:9000");
    }

    #[test]
    fn client_frames_are_masked() {
        let f = client_frame(1, b"hi");
        assert_eq!(f[0], 0x81);
        assert_eq!(f[1], 0x80 | 2);
        let mask = [f[2], f[3], f[4], f[5]];
        assert_eq!([f[6] ^ mask[0], f[7] ^ mask[1]], *b"hi");
    }
}
