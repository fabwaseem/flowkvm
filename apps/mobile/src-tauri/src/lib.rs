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

/// A WebSocket frame for the PC: (opcode, payload).
type Frame = (u8, Vec<u8>);

#[derive(Default)]
struct Remote {
    /// Messages for the connected PC.
    tx: Mutex<Option<mpsc::Sender<Frame>>>,
    /// Bumped by every connect/disconnect: an older connection stops.
    generation: AtomicU64,
}

#[derive(Clone, Serialize)]
struct StateEvent {
    /// "connecting", "waiting" (for Accept on the PC), "connected", "disconnected" or "error".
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
    if a.rsplit_once(':')
        .is_some_and(|(_, p)| p.parse::<u16>().is_ok())
    {
        a.to_string()
    } else {
        format!("{a}:47812")
    }
}

fn id_ok(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Percent-encode a name for a URL.
fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Ask the PC to let this phone in. An accepted phone goes on at once; a new one waits until
/// someone answers Accept / Decline on the PC (up to 90 seconds).
async fn pair(app: &AppHandle, hp: &str, id: &str, name: &str) -> Result<(), String> {
    let mut s = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(hp))
        .await
        .map_err(|_| "The PC didn't answer. Is it on the same Wi-Fi, with Phone remote on? (Update FlowKVM on the PC if it still doesn't: older versions don't open the phone port in Windows Firewall.)".to_string())?
        .map_err(|_| "Can't reach the PC. Is it on the same Wi-Fi, with Phone remote on?".to_string())?;
    s.write_all(
        format!(
            "GET /pair?id={id}&name={} HTTP/1.1\r\nHost: {hp}\r\nConnection: close\r\n\r\n",
            enc(name)
        )
        .as_bytes(),
    )
    .await
    .map_err(|e| e.to_string())?;
    emit_state(app, "waiting", "Accept this phone on the PC");
    let mut head = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(95), s.read_to_end(&mut head)).await;
    let head = String::from_utf8_lossy(&head);
    match head.split_whitespace().nth(1).unwrap_or("") {
        "204" | "200" => Ok(()),
        "403" => Err("The PC declined this phone. Try again in a minute.".into()),
        "408" => Err("Nobody answered on the PC. Try again and accept it there.".into()),
        "404" => Err("That PC's FlowKVM is too old for the app. Update it on the PC.".into()),
        "" => Err("The PC didn't answer.".into()),
        c => Err(format!("The PC answered {c}.")),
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
async fn open(hp: &str, id: &str) -> Result<TcpStream, String> {
    let mut s = TcpStream::connect(hp).await.map_err(|e| e.to_string())?;
    let _ = s.set_nodelay(true);
    use base64::Engine;
    let key = base64::engine::general_purpose::STANDARD.encode(noise().to_be_bytes().repeat(2));
    s.write_all(
        format!(
            "GET /ws?id={id} HTTP/1.1\r\nHost: {hp}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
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
async fn connect(
    app: AppHandle,
    remote: State<'_, Remote>,
    addr: String,
    id: String,
    name: String,
) -> Result<(), String> {
    if !id_ok(&id) {
        return Err("This phone's id is damaged: reinstall the app.".into());
    }
    let hp = host_port(&addr);
    let generation = remote.generation.fetch_add(1, Relaxed) + 1;
    emit_state(&app, "connecting", &hp);
    pair(&app, &hp, &id, &name).await?;
    forward_notifications(&app);
    // (WebSocket opcode, payload): 1 = JSON text, 2 = binary (microphone, camera).
    let (tx, mut rx) = mpsc::channel::<(u8, Vec<u8>)>(256);
    *remote.tx.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    let current = move |app: &AppHandle| {
        app.try_state::<Remote>()
            .is_some_and(|r| r.generation.load(Relaxed) == generation)
    };
    use tauri::Manager;
    tauri::async_runtime::spawn(async move {
        // Reconnect while this connection is the current one (Wi-Fi hiccups, PC restarts).
        while current(&app) {
            let s = match open(&hp, &id).await {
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
            // The PC's mouse and keyboard for this phone go to the control service (Android).
            let control = std::net::UdpSocket::bind("127.0.0.1:0").ok();
            let reader = async move {
                while let Ok(Some((op, data))) = read_frame(&mut r).await {
                    match op {
                        1 => {
                            if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&data) {
                                if v.get("ctl").is_some() {
                                    if let Some(c) = &control {
                                        let _ = c.send_to(&data, ("127.0.0.1", CONTROL_PORT));
                                    }
                                    continue;
                                }
                                let _ = app2.emit("remote-status", v);
                            }
                        }
                        // The PC's sound (to play here), as base64 for the page.
                        2 => {
                            use base64::Engine as _;
                            let b64 = base64::engine::general_purpose::STANDARD.encode(&data);
                            let _ = app2.emit("remote-bin", b64);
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
                            Some((op, m)) => {
                                if w.write_all(&client_frame(op, &m)).await.is_err() {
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
        let _ = tx.try_send((1, msg.to_string().into_bytes()));
    }
}

/// Where the control service sends the phone's notifications (to pass on to the PC).
const NOTIFY_PORT: u16 = 47820;

/// The phone's notifications, from the control service, go to the connected PC (which shows
/// them on the PC you're using). Started once.
fn forward_notifications(app: &AppHandle) {
    static STARTED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    let app = app.clone();
    STARTED.get_or_init(move || {
        let Ok(sock) = std::net::UdpSocket::bind(("127.0.0.1", NOTIFY_PORT)) else {
            return;
        };
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 8192];
            while let Ok(n) = sock.recv(&mut buf) {
                let Ok(v) = serde_json::from_slice::<serde_json::Value>(&buf[..n]) else {
                    continue;
                };
                if v.get("t").and_then(|t| t.as_str()) != Some("notify") {
                    continue;
                }
                use tauri::Manager;
                if let Some(r) = app.try_state::<Remote>() {
                    if let Some(tx) = r.tx.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                        let _ = tx.try_send((1, v.to_string().into_bytes()));
                    }
                }
            }
        });
    });
}

/// The control service's port (android/ControlService.kt).
const CONTROL_PORT: u16 = 47819;

/// Is the control service on (Settings → Accessibility → FlowKVM Remote)? Returns the screen
/// size in pixels, which the PC places in its arrangement.
#[tauri::command]
fn control_ready() -> Result<(u32, u32), String> {
    let s = std::net::UdpSocket::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_millis(400)))
        .map_err(|e| e.to_string())?;
    s.send_to(b"ping", ("127.0.0.1", CONTROL_PORT))
        .map_err(|e| e.to_string())?;
    let mut buf = [0u8; 64];
    let n = s.recv(&mut buf).map_err(|_| "off".to_string())?;
    let text = String::from_utf8_lossy(&buf[..n]);
    let mut it = text
        .split_whitespace()
        .skip(1)
        .map(|v| v.parse::<u32>().ok());
    match (it.next().flatten(), it.next().flatten()) {
        (Some(w), Some(h)) => Ok((w, h)),
        _ => Err("off".into()),
    }
}

/// Send binary data to the PC (the phone's microphone or camera): the request body.
#[tauri::command]
fn send_bin(remote: State<'_, Remote>, request: tauri::ipc::Request<'_>) {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return;
    };
    if let Some(tx) = remote.tx.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        // Dropped when the connection is busy (a newer frame follows soon).
        let _ = tx.try_send((2, data.clone()));
    }
}

/// Download a file the PC offered (sent from the PC's Devices page) into this phone's
/// Downloads folder. Returns where it went.
#[tauri::command]
async fn download(
    app: AppHandle,
    addr: String,
    id: String,
    token: String,
    name: String,
) -> Result<String, String> {
    if !id_ok(&id) || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("bad request".into());
    }
    let hp = host_port(&addr);
    let mut s = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(&hp))
        .await
        .map_err(|_| "The PC didn't answer.".to_string())?
        .map_err(|e| e.to_string())?;
    s.write_all(
        format!(
            "GET /download?id={id}&t={token} HTTP/1.1\r\nHost: {hp}\r\nConnection: close\r\n\r\n"
        )
        .as_bytes(),
    )
    .await
    .map_err(|e| e.to_string())?;
    let mut data = Vec::new();
    tokio::time::timeout(Duration::from_secs(600), s.read_to_end(&mut data))
        .await
        .map_err(|_| "The download took too long.".to_string())?
        .map_err(|e| e.to_string())?;
    let split = data
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("The PC sent nothing.")?;
    let head = String::from_utf8_lossy(&data[..split]).to_string();
    if !head.starts_with("HTTP/1.1 200") {
        return Err(format!(
            "The PC answered {}.",
            head.split_whitespace().nth(1).unwrap_or("?")
        ));
    }
    let body = &data[split + 4..];
    let dir = downloads_dir(&app).ok_or("No Downloads folder on this phone.")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let clean: String = name
        .chars()
        .filter(|c| {
            !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') && !c.is_control()
        })
        .collect();
    let clean = if clean.trim().is_empty() {
        "file".to_string()
    } else {
        clean
    };
    let (stem, ext) = match clean.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (clean.clone(), String::new()),
    };
    let mut path = dir.join(&clean);
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    std::fs::write(&path, body).map_err(|e| e.to_string())?;
    Ok(if cfg!(target_os = "android") {
        "Downloads".into()
    } else {
        dir.display().to_string()
    })
}

/// Where downloaded files go: the phone's Downloads folder (Android), the app's Documents
/// (iPhone: visible in the Files app).
fn downloads_dir(app: &AppHandle) -> Option<std::path::PathBuf> {
    use tauri::Manager;
    if cfg!(target_os = "android") {
        return Some(std::path::PathBuf::from("/storage/emulated/0/Download"));
    }
    if cfg!(target_os = "ios") {
        return app.path().document_dir().ok();
    }
    app.path().download_dir().ok()
}

#[tauri::command]
fn disconnect(app: AppHandle, remote: State<'_, Remote>) {
    remote.generation.fetch_add(1, Relaxed);
    *remote.tx.lock().unwrap_or_else(|e| e.into_inner()) = None;
    emit_state(&app, "disconnected", "");
}

/// Send a photo or file to a PC (it lands where that PC saves received files). The bytes are
/// the request body; the PC, this phone's id and the file name come as headers.
#[tauri::command]
async fn upload(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("no file".into());
    };
    let h = |k: &str| {
        request
            .headers()
            .get(k)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string()
    };
    let (hp, id, name) = (host_port(&h("addr")), h("id"), h("name"));
    if !id_ok(&id) {
        return Err("bad phone id".into());
    }
    let mut s = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(&hp))
        .await
        .map_err(|_| "The PC didn't answer.".to_string())?
        .map_err(|e| e.to_string())?;
    let head = format!(
        "POST /upload?id={id}&name={} HTTP/1.1\r\nHost: {hp}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        // (The page sends the name percent-encoded already.)
        name.chars().filter(|c| c.is_ascii_graphic()).collect::<String>(),
        data.len()
    );
    s.write_all(head.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    s.write_all(data).await.map_err(|e| e.to_string())?;
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(60), s.read_to_end(&mut answer)).await;
    let answer = String::from_utf8_lossy(&answer);
    match answer.split_whitespace().nth(1).unwrap_or("") {
        "204" | "200" => Ok(()),
        "413" => Err("That file is too big for the PC (200 MB at most).".into()),
        "404" => Err("Update FlowKVM on the PC to send files to it.".into()),
        c => Err(format!("The PC answered {c}.")),
    }
}

/// Wake a sleeping PC: a Wake-on-LAN "magic packet" for each of its network addresses
/// ("aa:bb:cc:dd:ee:ff"), broadcast on this network.
#[tauri::command]
fn wake(macs: Vec<String>) -> Result<usize, String> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
    sock.set_broadcast(true).map_err(|e| e.to_string())?;
    let mut sent = 0;
    for m in &macs {
        let Some(mac) = parse_mac(m) else { continue };
        let packet = magic_packet(mac);
        for port in [9, 7] {
            if sock.send_to(&packet, ("255.255.255.255", port)).is_ok() {
                sent += 1;
            }
        }
    }
    if sent == 0 {
        return Err("No address to wake this PC. Connect to it once while it is on.".into());
    }
    Ok(sent)
}

fn parse_mac(s: &str) -> Option<[u8; 6]> {
    let parts: Vec<u8> = s
        .split([':', '-'])
        .map(|p| u8::from_str_radix(p, 16))
        .collect::<Result<_, _>>()
        .ok()?;
    parts.try_into().ok()
}

fn magic_packet(mac: [u8; 6]) -> Vec<u8> {
    let mut p = vec![0xFF; 6];
    for _ in 0..16 {
        p.extend_from_slice(&mac);
    }
    p
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(Remote::default())
        .plugin(tauri_plugin_clipboard_manager::init())
        .invoke_handler(tauri::generate_handler![
            connect,
            send,
            send_bin,
            disconnect,
            upload,
            wake,
            download,
            control_ready
        ])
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
    fn wake_packets_are_right() {
        let mac = parse_mac("AA:bb:01:02:03:04").unwrap();
        assert_eq!(mac, [0xAA, 0xBB, 1, 2, 3, 4]);
        let p = magic_packet(mac);
        assert_eq!(p.len(), 102);
        assert_eq!(&p[..6], &[0xFF; 6]);
        assert_eq!(&p[96..], &mac);
        assert!(parse_mac("nope").is_none());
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
