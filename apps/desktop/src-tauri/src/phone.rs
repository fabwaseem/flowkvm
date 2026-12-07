//! Phone remote: any phone's browser (or the FlowKVM Remote app) becomes a touchpad and
//! keyboard for your PCs. This PC serves a page on the local network; the phone opens it and
//! asks to connect, and this PC shows Accept / Decline, like connecting two PCs. Accepted phones
//! are remembered (each one keeps a random id it was given) and connect at once from then on.
//!
//! Off by default. Plain HTTP on the local network (phones can't trust a self-signed
//! certificate without setup): only phones accepted here can send input.

use crate::AppState;
use flowkvm_protocol::keys::hid;
use flowkvm_protocol::{
    InputEvent, KeyCode, KeyEvent, MouseButton, MouseButtonEvent, MouseMove, MouseWheel, MoveMode,
    WheelAxis,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::Path;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const PAGE: &str = include_str!("../../../phone-ui/index.html");
static GENERATION: AtomicU64 = AtomicU64::new(0);
/// Phones waiting for Accept / Decline, by id: the answer (None until given). Every request
/// from the same phone (a retry, a reloaded page) waits for the same answer.
type Answer = tokio::sync::watch::Sender<Option<bool>>;
static PENDING: Mutex<Option<HashMap<String, (Answer, Instant)>>> = Mutex::new(None);
/// Addresses whose request was just declined (they can't ask again for a minute).
static DECLINED: Mutex<Option<HashMap<IpAddr, Instant>>> = Mutex::new(None);

/// Phones connected right now: their id, name, and a way to send them a message.
static LIVE: Mutex<Vec<LivePhone>> = Mutex::new(Vec::new());

struct LivePhone {
    id: String,
    session: u64,
    tx: tokio::sync::mpsc::UnboundedSender<Out>,
}

/// Something for a phone: a JSON message, or binary data (sound).
enum Out {
    Json(Value),
    Bin(Vec<u8>),
}

/// Binary frames between this PC and a phone: the first byte says what follows.
const BIN_MIC: u8 = 1; // phone → PC: rate u32 LE, channels u8, 16-bit LE samples
const BIN_CAM: u8 = 2; // phone → PC: one camera frame, JPEG
const BIN_SOUND: u8 = 3; // PC → phone: rate u32 LE, channels u8, 16-bit LE samples
const BIN_SCREEN: u8 = 4; // PC → phone: one picture of the monitor shown on the phone, JPEG

/// A phone as the app lists it under Devices.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct PhoneView {
    pub id: String,
    pub name: String,
    pub connected: bool,
}

/// Every allowed phone, and whether it is connected now.
pub(crate) fn phone_views(dir: &Path) -> Vec<PhoneView> {
    let live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    phones(dir)
        .into_iter()
        .map(|p| PhoneView {
            connected: live.iter().any(|l| l.id == p.id),
            id: p.id,
            name: p.name,
        })
        .collect()
}

/// Files offered to a phone, by download token: (the phone, the file).
static OFFERS: Mutex<Option<HashMap<String, (String, std::path::PathBuf)>>> = Mutex::new(None);

/// Offer files to a connected phone: it downloads each one (GET /download). Returns how many
/// were offered (0 when the phone isn't connected).
pub(crate) fn send_files(id: &str, paths: &[std::path::PathBuf]) -> usize {
    let mut n = 0;
    for p in paths.iter().filter(|p| p.is_file()) {
        let token = {
            let mut b = [0u8; 16];
            let _ = getrandom_fill(&mut b);
            b.iter().map(|x| format!("{x:02x}")).collect::<String>()
        };
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file")
            .to_string();
        let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        OFFERS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_or_insert_with(HashMap::new)
            .insert(token.clone(), (id.to_string(), p.clone()));
        let msg = json!({ "file_offer": { "name": name, "size": size, "token": token } });
        if send_to_phone(id, msg) {
            n += 1;
        }
    }
    n
}

/// Random bytes for download tokens (they only need to be unguessable).
fn getrandom_fill(b: &mut [u8]) -> std::io::Result<()> {
    use std::hash::{BuildHasher, Hasher};
    for chunk in b.chunks_mut(8) {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
        );
        let v = h.finish().to_le_bytes();
        chunk.copy_from_slice(&v[..chunk.len()]);
    }
    Ok(())
}

/// Send a message to a connected phone; false when it isn't connected.
pub(crate) fn send_to_phone(id: &str, msg: Value) -> bool {
    LIVE.lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .filter(|l| l.id == id)
        .any(|l| l.tx.send(Out::Json(msg.clone())).is_ok())
}

/// A phone allowed to control this PC.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Phone {
    pub id: String,
    pub name: String,
}

/// Phones allowed here.
pub(crate) fn phones(dir: &Path) -> Vec<Phone> {
    std::fs::read_to_string(dir.join("phones.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_phones(dir: &Path, list: &[Phone]) {
    if let Ok(t) = serde_json::to_string_pretty(list) {
        let _ = std::fs::write(dir.join("phones.json"), t);
    }
}

/// Stop allowing a phone (it has to be accepted again).
pub(crate) fn forget(dir: &Path, id: &str) {
    let mut l = phones(dir);
    l.retain(|p| p.id != id);
    save_phones(dir, &l);
}

/// The answer to a phone's request (Accept / Decline on this PC).
pub(crate) fn decide(id: &str, accept: bool) {
    let entry = PENDING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .remove(id);
    if let Some((tx, _)) = entry {
        let _ = tx.send(Some(accept));
    }
}

fn trusted(dir: &Path, id: &str) -> bool {
    valid_id(id) && phones(dir).iter().any(|p| p.id == id)
}

/// Ids are 32 hex characters, made by the phone.
fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn recently_declined(ip: IpAddr) -> bool {
    let mut g = DECLINED.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    m.retain(|_, t| t.elapsed() < Duration::from_secs(60));
    m.contains_key(&ip)
}

/// A query parameter, URL-decoded.
fn param(query: &str, name: &str) -> String {
    let raw = query
        .split('&')
        .find_map(|kv| kv.strip_prefix(name)?.strip_prefix('='))
        .unwrap_or("");
    let mut out = Vec::with_capacity(raw.len());
    let b = raw.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => match u8::from_str_radix(&raw[i + 1..i + 3], 16) {
                Ok(v) => {
                    out.push(v);
                    i += 2;
                }
                Err(_) => out.push(b'%'),
            },
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn reply(status: &str) -> String {
    format!("HTTP/1.1 {status}\r\nCache-Control: no-store\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
}

/// Start or stop the server to match the settings.
pub(crate) fn sync(app: &AppHandle) {
    let gen = GENERATION.fetch_add(1, Relaxed) + 1;
    let Some(s) = app.try_state::<AppState>() else {
        return;
    };
    let cfg = s.engine.config();
    if !cfg.app.phone_remote {
        return;
    }
    let dir = std::path::PathBuf::from(s.engine.status().config_dir);
    let port = cfg.app.phone_port;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // The previous server (settings just changed) lets go of the port within a second.
        let mut tries = 0;
        let listener = loop {
            match tokio::net::TcpListener::bind(("0.0.0.0", port)).await {
                Ok(l) => break l,
                Err(e) if tries < 8 => {
                    tries += 1;
                    tracing::debug!(port, error = %e, "phone remote port busy, retrying");
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    if GENERATION.load(Relaxed) != gen {
                        return;
                    }
                }
                Err(e) => {
                    tracing::warn!(port, error = %e, "phone remote can't listen");
                    return;
                }
            }
        };
        tracing::info!(port, "phone remote listening");
        loop {
            let accepted = tokio::time::timeout(Duration::from_secs(1), listener.accept()).await;
            if GENERATION.load(Relaxed) != gen {
                break;
            }
            let Ok(Ok((stream, peer))) = accepted else {
                continue;
            };
            let _ = stream.set_nodelay(true);
            let (app, dir) = (app.clone(), dir.clone());
            tauri::async_runtime::spawn(async move {
                let _ = handle(stream, peer.ip(), &app, &dir, gen).await;
            });
        }
    });
}

async fn handle(
    mut s: TcpStream,
    ip: IpAddr,
    app: &AppHandle,
    dir: &Path,
    gen: u64,
) -> std::io::Result<()> {
    // The request head (it may arrive in several pieces).
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let deadline = Instant::now() + Duration::from_secs(5);
    while !head_complete(&buf) && buf.len() < 16 * 1024 {
        let left = deadline.saturating_duration_since(Instant::now());
        let n = tokio::time::timeout(left, s.read(&mut chunk))
            .await
            .map_err(|_| std::io::Error::other("timeout"))??;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let req = String::from_utf8_lossy(&buf).to_string();
    let first = req.lines().next().unwrap_or("");
    let target = first.split_whitespace().nth(1).unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let header = |name: &str| {
        req.lines().find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case(name)
                .then(|| v.trim().to_string())
        })
    };
    match path {
        "/" | "/index.html" => {
            let body = PAGE;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            s.write_all(resp.as_bytes()).await
        }
        // A phone asks to connect: allowed phones go on at once; a new one waits for
        // Accept / Decline on this PC (up to 90 seconds).
        "/pair" => {
            let id = param(query, "id");
            let name: String = param(query, "name").chars().take(40).collect();
            let name = if name.trim().is_empty() {
                "Phone".to_string()
            } else {
                name
            };
            if !valid_id(&id) {
                return s.write_all(reply("400 Bad Request").as_bytes()).await;
            }
            if trusted(dir, &id) {
                return s.write_all(reply("204 No Content").as_bytes()).await;
            }
            if recently_declined(ip) {
                return s.write_all(reply("403 Forbidden").as_bytes()).await;
            }
            // Join the request already waiting for this phone, or ask the user.
            let (mut rx, first) = {
                let mut g = PENDING.lock().unwrap_or_else(|e| e.into_inner());
                let m = g.get_or_insert_with(HashMap::new);
                m.retain(|_, (_, t)| t.elapsed() < Duration::from_secs(120));
                match m.get(&id) {
                    Some((tx, _)) => (tx.subscribe(), false),
                    None => {
                        let (tx, rx) = tokio::sync::watch::channel(None);
                        m.insert(id.clone(), (tx, Instant::now()));
                        (rx, true)
                    }
                }
            };
            if first {
                tracing::info!(%ip, %name, "phone asks to connect");
                crate::show_main(app);
                let _ = app.emit("phone-request", json!({ "id": id, "name": name }));
            }
            let answer =
                tokio::time::timeout(Duration::from_secs(90), rx.wait_for(|a| a.is_some()))
                    .await
                    .ok()
                    .and_then(|r| r.ok().and_then(|a| *a));
            match answer {
                Some(true) => {
                    // The answer may reach several requests: save the phone once.
                    let mut l = phones(dir);
                    if !l.iter().any(|p| p.id == id) {
                        l.push(Phone { id, name });
                        save_phones(dir, &l);
                    }
                    s.write_all(reply("204 No Content").as_bytes()).await
                }
                Some(false) => {
                    DECLINED
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .get_or_insert_with(HashMap::new)
                        .insert(ip, Instant::now());
                    s.write_all(reply("403 Forbidden").as_bytes()).await
                }
                None => {
                    // Nobody answered: the prompt goes away; asking again shows it again.
                    if first {
                        PENDING
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .get_or_insert_with(HashMap::new)
                            .remove(&id);
                        let _ = app.emit("phone-request-done", json!({ "id": id }));
                    }
                    s.write_all(reply("408 Request Timeout").as_bytes()).await
                }
            }
        }
        // A file this PC offered to the phone ("Send files" under Devices).
        "/download" => {
            let id = param(query, "id");
            let token = param(query, "t");
            let file = OFFERS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .get_or_insert_with(HashMap::new)
                .get(&token)
                .filter(|(phone, _)| *phone == id && trusted(dir, &id))
                .map(|(_, p)| p.clone());
            let Some(path) = file else {
                return s.write_all(reply("404 Not Found").as_bytes()).await;
            };
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file")
                .replace('"', "");
            let mut f = tokio::fs::File::open(&path).await?;
            let len = f.metadata().await?.len();
            s.write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {len}\r\nContent-Disposition: attachment; filename=\"{name}\"\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
                )
                .as_bytes(),
            )
            .await?;
            tokio::io::copy(&mut f, &mut s).await?;
            tracing::info!(%ip, file = %name, "phone remote: file sent to the phone");
            Ok(())
        }
        // A photo or file from the phone, saved where received files go.
        "/upload" => {
            // A refused upload: answer, then read what is still coming for a moment, so the
            // phone sees the answer instead of a broken connection.
            async fn refuse(mut s: TcpStream, status: &str) -> std::io::Result<()> {
                s.write_all(reply(status).as_bytes()).await?;
                let _ = s.shutdown().await;
                let mut sink = [0u8; 16 * 1024];
                let until = Instant::now() + Duration::from_secs(3);
                while let Ok(Ok(n)) = tokio::time::timeout(
                    until.saturating_duration_since(Instant::now()),
                    s.read(&mut sink),
                )
                .await
                {
                    if n == 0 {
                        break;
                    }
                }
                Ok(())
            }
            if !trusted(dir, &param(query, "id")) {
                return refuse(s, "401 Unauthorized").await;
            }
            let len: usize = header("Content-Length")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            if len == 0 || len > MAX_UPLOAD {
                return refuse(s, "413 Payload Too Large").await;
            }
            let start = buf
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map_or(buf.len(), |p| p + 4);
            let mut body = buf[start..].to_vec();
            while body.len() < len {
                let n = tokio::time::timeout(Duration::from_secs(30), s.read(&mut chunk))
                    .await
                    .map_err(|_| std::io::Error::other("timeout"))??;
                if n == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..n]);
            }
            body.truncate(len);
            if body.len() < len {
                return s.write_all(reply("400 Bad Request").as_bytes()).await;
            }
            let name = param(query, "name");
            match save_upload(app, &name, &body) {
                Ok(path) => {
                    tracing::info!(%ip, path = %path.display(), "phone remote: file received");
                    let _ = app.emit(
                        "engine-event",
                        flowkvm_core::status::EngineEvent::Notice {
                            message: format!(
                                "Received {} from your phone",
                                path.file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("a file")
                            ),
                        },
                    );
                    s.write_all(reply("204 No Content").as_bytes()).await
                }
                Err(e) => {
                    tracing::warn!(error = %e, "phone remote: couldn't save the file");
                    s.write_all(reply("500 Internal Server Error").as_bytes())
                        .await
                }
            }
        }
        "/ws" => {
            if !trusted(dir, &param(query, "id")) {
                tracing::info!(%ip, "phone remote: phone not allowed");
                return s.write_all(reply("401 Unauthorized").as_bytes()).await;
            }
            let Some(key) = header("Sec-WebSocket-Key") else {
                return s
                    .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n")
                    .await;
            };
            let accept = ws_accept(&key);
            s.write_all(
                format!(
                    "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
                )
                .as_bytes(),
            )
            .await?;
            tracing::info!(%ip, "phone remote connected");
            let id = param(query, "id");
            let name = phones(dir)
                .into_iter()
                .find(|p| p.id == id)
                .map(|p| p.name)
                .unwrap_or_else(|| "Phone".into());
            session(s, app, gen, id, name).await
        }
        _ => {
            s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await
        }
    }
}

/// Largest photo or file a phone may send (bytes).
const MAX_UPLOAD: usize = 200 * 1024 * 1024;

/// Save a file from the phone in the received-files folder, under a name that isn't taken.
fn save_upload(app: &AppHandle, name: &str, data: &[u8]) -> std::io::Result<std::path::PathBuf> {
    let st = app
        .try_state::<AppState>()
        .ok_or_else(|| std::io::Error::other("not running"))?;
    let dir = std::path::PathBuf::from(st.engine.status().received_dir);
    std::fs::create_dir_all(&dir)?;
    let clean: String = name
        .chars()
        .filter(|c| {
            !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') && !c.is_control()
        })
        .take(120)
        .collect();
    let clean = clean.trim().trim_start_matches('.').to_string();
    let clean = if clean.is_empty() {
        "photo.jpg".to_string()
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
    std::fs::write(&path, data)?;
    Ok(path)
}

/// Whether the whole request head (up to the blank line) has arrived.
fn head_complete(buf: &[u8]) -> bool {
    buf.windows(4).any(|w| w == b"\r\n\r\n")
}

/// Exchange messages with a connected phone until it closes.
async fn session(
    s: TcpStream,
    app: &AppHandle,
    gen: u64,
    phone_id: String,
    phone_name: String,
) -> std::io::Result<()> {
    static SESSIONS: AtomicU64 = AtomicU64::new(1);
    let (mut r, w) = s.into_split();
    let w = std::sync::Arc::new(tokio::sync::Mutex::new(w));
    // Messages for the phone from anywhere (sending it files, this PC's clipboard…).
    let (out_tx, mut out_rx) = tokio::sync::mpsc::unbounded_channel::<Out>();
    // This PC's sound, playing on the phone while it asks for it.
    let mut sound: Option<Box<dyn Send>> = None;
    // "Use as a screen": the task sending pictures of a monitor, and how many wait to be sent
    // (a new one is only made when the phone keeps up).
    let mut view: Option<tauri::async_runtime::JoinHandle<()>> = None;
    let frames_queued = std::sync::Arc::new(AtomicU32::new(0));
    // This PC's mouse and keyboard controlling the phone (Android): its place in the
    // arrangement and the task forwarding input to it.
    let mut control: Option<(u64, tauri::async_runtime::JoinHandle<()>)> = None;
    let mut control_size: Option<(u32, u32)> = None;
    // The phone's id (32 hex digits) is its machine id in the arrangement.
    let phone_mid: Option<[u8; 16]> = (phone_id.len() == 32)
        .then(|| {
            let mut m = [0u8; 16];
            for (i, b) in m.iter_mut().enumerate() {
                *b = u8::from_str_radix(&phone_id[i * 2..i * 2 + 2], 16).ok()?;
            }
            Some(m)
        })
        .flatten();
    let session_no = SESSIONS.fetch_add(1, Relaxed);
    tracing::info!(phone = %phone_name, "phone connected");
    LIVE.lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(LivePhone {
            id: phone_id.clone(),
            session: session_no,
            tx: out_tx.clone(),
        });
    let _ = app.emit("phones-changed", ());
    let w_out = w.clone();
    let queued = frames_queued.clone();
    let pusher = tauri::async_runtime::spawn(async move {
        while let Some(m) = out_rx.recv().await {
            let screen = matches!(&m, Out::Bin(b) if b.first() == Some(&BIN_SCREEN));
            let frame = match m {
                Out::Json(v) => ws_frame(1, v.to_string().as_bytes()),
                Out::Bin(b) => ws_frame(2, &b),
            };
            let sent = w_out.lock().await.write_all(&frame).await.is_ok();
            if screen {
                queued.fetch_sub(1, Relaxed);
            }
            if !sent {
                break;
            }
        }
    });
    let w2 = w.clone();
    let app2 = app.clone();
    // Status to the phone: who has the pointer and the PCs it can switch to.
    let status = tauri::async_runtime::spawn(async move {
        let w = w2;
        // This PC's clipboard goes to the phone when it changes (not what was there before).
        let mut last_clip = app2
            .try_state::<AppState>()
            .and_then(|a| a.engine.clipboard_history().first().map(|c| c.0.clone()));
        loop {
            if GENERATION.load(Relaxed) != gen {
                break;
            }
            let Some(st) = app2.try_state::<AppState>().map(|a| a.engine.status()) else {
                break;
            };
            let mut names: HashMap<String, String> = st
                .sessions
                .iter()
                .map(|x| (x.machine_id.clone(), x.name.clone()))
                .collect();
            // Phones in the arrangement (their id is their machine id).
            for p in phones(std::path::Path::new(&st.config_dir)) {
                names.entry(p.id).or_insert(p.name);
            }
            let msg = json!({
                "pc": st.machine_name,
                "pointer_on": if st.control_is_local { st.machine_name.clone() } else { st.control_owner.clone() },
                "pcs": st.switch_order.iter().map(|id| json!({
                    "id": id,
                    "name": if id.is_empty() { st.machine_name.as_str() } else { names.get(id.as_str()).map(String::as_str).unwrap_or("PC") },
                })).collect::<Vec<_>>(),
                // To wake this PC from the phone app (Wake-on-LAN).
                "macs": st.local_device.macs.iter().map(|m| m.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":")).collect::<Vec<_>>(),
                // Settings the phone can change.
                "settings": settings_view(&app2),
                // What the phone's microphone and camera become here (None: nothing to show
                // them in: install VB-CABLE / OBS Studio).
                "virtual_mic": st.virtual_mic,
                "virtual_cam": st.virtual_cam,
            });
            let clip = app2
                .try_state::<AppState>()
                .and_then(|a| a.engine.clipboard_history().first().map(|c| c.0.clone()));
            if clip.is_some() && clip != last_clip {
                last_clip = clip.clone();
                let push = json!({ "clip_push": clip });
                let _ = w
                    .lock()
                    .await
                    .write_all(&ws_frame(1, push.to_string().as_bytes()))
                    .await;
            }
            if w.lock()
                .await
                .write_all(&ws_frame(1, msg.to_string().as_bytes()))
                .await
                .is_err()
            {
                break;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
    let result = async {
        loop {
            let Some((op, data)) = read_frame(&mut r).await? else {
                break;
            };
            match op {
                1 => {
                    if let Ok(v) = serde_json::from_slice::<Value>(&data) {
                        // The phone can be controlled from here (its control service is on):
                        // join the arrangement, or leave it.
                        if v.get("t").and_then(Value::as_str) == Some("screen") {
                            let on = v.get("control").and_then(Value::as_bool).unwrap_or(false);
                            let w = v.get("w").and_then(Value::as_u64).unwrap_or(0) as u32;
                            let h = v.get("h").and_then(Value::as_u64).unwrap_or(0) as u32;
                            // Offered again (the app reconnected its page): keep what is there,
                            // so the pointer isn't pulled back from the phone.
                            if on && control_size == Some((w, h)) && control.is_some() {
                                continue;
                            }
                            control_size = on.then_some((w, h));
                            if let (Some((g, task)), Some(mid)) = (control.take(), phone_mid) {
                                task.abort();
                                if let Some(a) = app.try_state::<AppState>() {
                                    a.engine.detach_phone(mid, g);
                                }
                            }
                            if on && w > 0 && h > 0 {
                                if let (Some(a), Some(mid)) =
                                    (app.try_state::<AppState>(), phone_mid)
                                {
                                    if let Some((g, mut rx)) =
                                        a.engine.attach_phone(mid, &phone_name, w, h)
                                    {
                                        let tx = out_tx.clone();
                                        let task = tauri::async_runtime::spawn(async move {
                                            while let Some(o) = rx.recv().await {
                                                if let Some(m) = control_message(&o.msg) {
                                                    if tx.send(Out::Json(m)).is_err() {
                                                        break;
                                                    }
                                                }
                                            }
                                        });
                                        control = Some((g, task));
                                    }
                                }
                            }
                            continue;
                        }
                        // "Use as a screen": pictures of one of this PC's monitors, on or off.
                        if v.get("t").and_then(Value::as_str) == Some("view") {
                            if let Some(t) = view.take() {
                                t.abort();
                            }
                            let on = v.get("on").and_then(Value::as_bool).unwrap_or(false);
                            let id = v.get("m").and_then(Value::as_str).unwrap_or("").to_string();
                            let dim = |k: &str| {
                                (v.get(k).and_then(Value::as_f64).unwrap_or(1280.0) as u32)
                                    .clamp(320, 2560)
                            };
                            let (mw, mh) = (dim("w"), dim("h"));
                            if let (true, Some(a)) = (on, app.try_state::<AppState>()) {
                                let engine = a.engine.clone();
                                let tx = out_tx.clone();
                                let q = frames_queued.clone();
                                q.store(0, Relaxed);
                                tracing::info!(monitor = %id, mw, mh, "showing a screen on the phone");
                                view = Some(tauri::async_runtime::spawn(async move {
                                    let mut tick = tokio::time::interval(
                                        std::time::Duration::from_millis(70),
                                    );
                                    tick.set_missed_tick_behavior(
                                        tokio::time::MissedTickBehavior::Skip,
                                    );
                                    let mut failed = 0u32;
                                    loop {
                                        tick.tick().await;
                                        if q.load(Relaxed) >= 2 {
                                            continue; // the phone hasn't caught up
                                        }
                                        let (e, id) = (engine.clone(), id.clone());
                                        let pic = tauri::async_runtime::spawn_blocking(move || {
                                            e.screen_frame(&id, mw, mh, 70)
                                        })
                                        .await
                                        .ok()
                                        .flatten();
                                        let Some(jpeg) = pic else {
                                            failed += 1;
                                            if failed == 15 {
                                                let _ = tx.send(Out::Json(json!({
                                                    "view_error": "This PC's screen can't be read right now."
                                                })));
                                            }
                                            continue;
                                        };
                                        failed = 0;
                                        let mut b = Vec::with_capacity(jpeg.len() + 1);
                                        b.push(BIN_SCREEN);
                                        b.extend_from_slice(&jpeg);
                                        q.fetch_add(1, Relaxed);
                                        if tx.send(Out::Bin(b)).is_err() {
                                            break;
                                        }
                                    }
                                }));
                            }
                            continue;
                        }
                        // This PC's sound to the phone, on or off.
                        if v.get("t").and_then(Value::as_str) == Some("sound") {
                            let on = v.get("on").and_then(Value::as_bool).unwrap_or(false);
                            sound = None;
                            if on {
                                let tx = out_tx.clone();
                                sound = app.try_state::<AppState>().and_then(|a| {
                                    a.engine.start_sound_capture(Box::new(move |rate, ch, s| {
                                        // Quiet is not sent.
                                        if s.iter().all(|&x| x.unsigned_abs() < 8) {
                                            return;
                                        }
                                        let mut b = Vec::with_capacity(6 + s.len() * 2);
                                        b.push(BIN_SOUND);
                                        b.extend_from_slice(&rate.to_le_bytes());
                                        b.push(ch.min(8) as u8);
                                        for x in s {
                                            b.extend_from_slice(&x.to_le_bytes());
                                        }
                                        let _ = tx.send(Out::Bin(b));
                                    }))
                                });
                                tracing::info!(
                                    on = sound.is_some(),
                                    "this PC's sound to the phone"
                                );
                            }
                            continue;
                        }
                        // A notification on the phone (FlowKVM Remote's control service).
                        if v.get("t").and_then(Value::as_str) == Some("notify") {
                            if let Some(a) = app.try_state::<AppState>() {
                                let f = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
                                a.engine.phone_notification(
                                    &phone_name,
                                    f("app"),
                                    f("title"),
                                    f("body"),
                                );
                            }
                            continue;
                        }
                        if let Some(reply) = on_message(app, &v) {
                            w.lock()
                                .await
                                .write_all(&ws_frame(1, reply.to_string().as_bytes()))
                                .await?;
                        }
                    }
                }
                2 => on_binary(app, &data),
                8 => break,
                _ => {}
            }
            if GENERATION.load(Relaxed) != gen {
                break;
            }
        }
        Ok::<(), std::io::Error>(())
    }
    .await;
    status.abort();
    pusher.abort();
    if let Some(t) = view.take() {
        t.abort();
    }
    if let (Some((g, task)), Some(mid)) = (control.take(), phone_mid) {
        task.abort();
        if let Some(a) = app.try_state::<AppState>() {
            a.engine.detach_phone(mid, g);
        }
    }
    LIVE.lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|l| l.session != session_no);
    let _ = app.emit("phones-changed", ());
    let _ = out_tx;
    result
}

/// Input for a controlled phone, as its control service understands it.
fn control_message(m: &flowkvm_core::router::OutMsg) -> Option<Value> {
    use flowkvm_core::router::OutMsg;
    Some(match m {
        OutMsg::Input(InputEvent::Move(mv)) => {
            if mv.mode == MoveMode::Absolute {
                json!({ "ctl": "m", "x": mv.x, "y": mv.y })
            } else {
                json!({ "ctl": "r", "x": mv.x, "y": mv.y })
            }
        }
        OutMsg::Input(InputEvent::Button(b)) => json!({
            "ctl": "b",
            "b": match b.button {
                MouseButton::Left => "left",
                MouseButton::Right => "right",
                MouseButton::Middle => "middle",
                MouseButton::X1 => "back",
                MouseButton::X2 => "forward",
            },
            "d": b.down,
        }),
        OutMsg::Input(InputEvent::Wheel(w)) => json!({
            "ctl": "w",
            "v": w.axis == WheelAxis::Vertical,
            "d": w.delta,
        }),
        OutMsg::Input(InputEvent::Key(k)) => json!({
            "ctl": "k",
            "p": k.code.page,
            "u": k.code.usage,
            "up": k.up,
        }),
        // The pointer went to another PC: the phone hides its pointer and lets go.
        OutMsg::ReleaseAll | OutMsg::Snapshot(_) => json!({ "ctl": "away" }),
        OutMsg::LockState(_) => return None,
    })
}

/// Binary data from the phone: its microphone or camera.
fn on_binary(app: &AppHandle, data: &[u8]) {
    let Some(s) = app.try_state::<AppState>() else {
        return;
    };
    match data.first() {
        Some(&BIN_MIC) if data.len() > 6 => {
            let rate = u32::from_le_bytes([data[1], data[2], data[3], data[4]]);
            let ch = data[5].max(1) as u16;
            if !(8000..=192_000).contains(&rate) {
                return;
            }
            let pcm: Vec<i16> = data[6..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_le_bytes(*b))
                .collect();
            s.engine.play_mic(rate, ch, pcm);
        }
        Some(&BIN_CAM) if data.len() > 4 => s.engine.show_cam_frame(&data[1..]),
        _ => {}
    }
}

/// The settings the phone shows and can change, with their values now.
fn settings_view(app: &AppHandle) -> Value {
    let Some(s) = app.try_state::<AppState>() else {
        return json!({});
    };
    let st = s.engine.status();
    let c = s.engine.config();
    json!({
        "sharing": st.sharing_enabled,
        "stay": st.stay,
        "broadcast": st.broadcast,
        "clipboard": c.clipboard.enabled,
        "two_way": c.input.two_way,
        "audio": c.input.audio_follows_pointer,
        "dim": c.input.dim_other_screens,
        "find_pointer": c.input.find_pointer,
        "edge_hint": c.input.edge_hint,
        "lock_together": c.input.lock_together,
    })
}

/// Change a setting from the phone.
fn set_setting(app: &AppHandle, key: &str, on: bool) {
    let Some(s) = app.try_state::<AppState>() else {
        return;
    };
    let e = &s.engine;
    let r = match key {
        "sharing" => e.set_sharing(on),
        "stay" => {
            e.set_stay(on);
            Ok(())
        }
        "broadcast" => e.set_broadcast(on),
        _ => {
            let mut c = e.config();
            match key {
                "clipboard" => c.clipboard.enabled = on,
                "two_way" => c.input.two_way = on,
                "audio" => c.input.audio_follows_pointer = on,
                "dim" => c.input.dim_other_screens = on,
                "find_pointer" => c.input.find_pointer = on,
                "edge_hint" => c.input.edge_hint = on,
                "lock_together" => c.input.lock_together = on,
                _ => return,
            }
            e.update_config(c)
        }
    };
    match r {
        Ok(()) => {
            tracing::info!(key, on, "setting changed from the phone");
            let _ = app.emit("config-changed", ());
        }
        Err(err) => tracing::warn!(key, error = %err, "phone couldn't change a setting"),
    }
}

/// One message from the phone; some get an answer.
fn on_message(app: &AppHandle, v: &Value) -> Option<Value> {
    let s = app.try_state::<AppState>()?;
    let num = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let mut ev: Vec<InputEvent> = Vec::new();
    match v.get("t").and_then(Value::as_str).unwrap_or("") {
        "m" => ev.push(InputEvent::Move(MouseMove {
            mode: MoveMode::Relative,
            x: num("x").round() as i32,
            y: num("y").round() as i32,
        })),
        "b" => {
            let button = match num("b") as u8 {
                2 => MouseButton::Right,
                3 => MouseButton::Middle,
                _ => MouseButton::Left,
            };
            let down = v.get("d").and_then(Value::as_bool).unwrap_or(false);
            ev.push(InputEvent::Button(MouseButtonEvent { button, down }));
        }
        "w" => {
            for (axis, d) in [
                (WheelAxis::Vertical, num("y")),
                (WheelAxis::Horizontal, num("x")),
            ] {
                let delta = d.round() as i32;
                if delta != 0 {
                    ev.push(InputEvent::Wheel(MouseWheel {
                        axis,
                        delta,
                        continuous: true,
                    }));
                }
            }
        }
        // Pinch: zoom in or out (Ctrl + scroll, what apps zoom with).
        "z" => {
            let delta = num("d").round() as i32;
            if delta != 0 {
                let key = |up| {
                    InputEvent::Key(KeyEvent {
                        code: hid::LEFT_CTRL,
                        up,
                        repeat: false,
                    })
                };
                ev.push(key(false));
                ev.push(InputEvent::Wheel(MouseWheel {
                    axis: WheelAxis::Vertical,
                    delta,
                    continuous: true,
                }));
                ev.push(key(true));
            }
        }
        "k" => {
            for c in v.get("c").and_then(Value::as_str).unwrap_or("").chars() {
                if let Some((code, shift)) = char_key(c) {
                    tap(&mut ev, code, shift);
                }
            }
        }
        "s" => {
            if let Some(c) = special_key(v.get("k").and_then(Value::as_str).unwrap_or("")) {
                tap(&mut ev, c, false);
            }
        }
        // A shortcut: "ctrl+c", "alt+tab", "win".
        "x" => ev.extend(combo(v.get("c").and_then(Value::as_str).unwrap_or(""))),
        "sw" => {
            let id = v.get("id").and_then(Value::as_str).unwrap_or("");
            let _ = s.engine.switch_to(id);
        }
        // A setting changed on the phone.
        "set" => {
            let key = v.get("k").and_then(Value::as_str).unwrap_or("");
            let on = v.get("v").and_then(Value::as_bool).unwrap_or(false);
            set_setting(app, key, on);
        }
        // Actions from the phone: lock, or sleep / restart / shut down all PCs.
        "act" => {
            use flowkvm_protocol::PowerAction;
            match v.get("k").and_then(Value::as_str).unwrap_or("") {
                "lock" => s.engine.lock_screen(),
                "sleep_all" => s.engine.power_all(PowerAction::Sleep),
                "restart_all" => s.engine.power_all(PowerAction::Restart),
                "shutdown_all" => s.engine.power_all(PowerAction::ShutDown),
                _ => {}
            }
        }
        // The laser pointer: a ring where the pointer is, on whichever PC has it.
        "f" => s.engine.find_pointer(),
        // The phone's text onto this PC's clipboard (shared with the other PCs as usual).
        "cs" => {
            if let Some(text) = v.get("c").and_then(Value::as_str) {
                s.engine.set_clipboard_text(text.to_string());
            }
        }
        // "Use as a screen": this PC's monitors to choose from.
        "vl" => {
            let screens: Vec<Value> = s
                .engine
                .monitors()
                .iter()
                .enumerate()
                .map(|(i, m)| {
                    json!({ "id": m.id, "n": i + 1, "w": m.width, "h": m.height, "primary": m.primary })
                })
                .collect();
            return Some(json!({ "screens": screens }));
        }
        // A touch on the screen shown on the phone: k = d (down), m (move), u (up), r (right
        // click), w (scroll, dy); x and y from 0 to 1 across the picture.
        "vt" => {
            let id = v.get("m").and_then(Value::as_str).unwrap_or("");
            let mon = s.engine.monitors().into_iter().find(|m| m.id == id)?;
            let (x, y) = flowkvm_core::screenview::touch_point(&mon, num("x"), num("y"));
            ev.push(InputEvent::Move(MouseMove {
                mode: MoveMode::Absolute,
                x,
                y,
            }));
            match v.get("k").and_then(Value::as_str).unwrap_or("") {
                "d" => ev.push(InputEvent::Button(MouseButtonEvent {
                    button: MouseButton::Left,
                    down: true,
                })),
                "u" => ev.push(InputEvent::Button(MouseButtonEvent {
                    button: MouseButton::Left,
                    down: false,
                })),
                "r" => {
                    for down in [true, false] {
                        ev.push(InputEvent::Button(MouseButtonEvent {
                            button: MouseButton::Right,
                            down,
                        }));
                    }
                }
                "w" => {
                    let delta = num("dy").round() as i32;
                    if delta != 0 {
                        ev.push(InputEvent::Wheel(MouseWheel {
                            axis: WheelAxis::Vertical,
                            delta,
                            continuous: true,
                        }));
                    }
                }
                _ => {}
            }
        }
        // This PC's clipboard text to the phone.
        "cg" => {
            let text = s.engine.clipboard_text().unwrap_or_default();
            let text: String = text.chars().take(60_000).collect();
            return Some(json!({ "clip": text }));
        }
        _ => {}
    }
    if !ev.is_empty() {
        s.engine.remote_input(&ev);
    }
    None
}

/// A named key ("Enter", "ArrowLeft"…).
fn special_key(name: &str) -> Option<KeyCode> {
    named_key(&name.to_ascii_lowercase())
}

/// A key by name: the page's key names ("Enter", "ArrowLeft"), shortcut names ("pgup", "f5")
/// and media keys ("volumeup", "playpause"). Case-insensitive (pass it lowercase).
fn named_key(name: &str) -> Option<KeyCode> {
    use flowkvm_protocol::keys::PAGE_CONSUMER;
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        if (1..=12).contains(&n) {
            return Some(KeyCode::kb(0x3A + n - 1));
        }
    }
    Some(match name {
        "enter" | "return" => hid::ENTER,
        "backspace" => hid::BACKSPACE,
        "escape" | "esc" => hid::ESCAPE,
        "tab" => hid::TAB,
        "space" => hid::SPACE,
        "arrowleft" | "left" => hid::LEFT,
        "arrowright" | "right" => hid::RIGHT,
        "arrowup" | "up" => hid::UP,
        "arrowdown" | "down" => hid::DOWN,
        "delete" | "del" => hid::DELETE,
        "insert" | "ins" => hid::INSERT,
        "home" => hid::HOME,
        "end" => hid::END,
        "pageup" | "pgup" => hid::PAGE_UP,
        "pagedown" | "pgdn" => hid::PAGE_DOWN,
        "printscreen" | "prtsc" => KeyCode::kb(0x46),
        "volumeup" => KeyCode::new(PAGE_CONSUMER, 0xE9),
        "volumedown" => KeyCode::new(PAGE_CONSUMER, 0xEA),
        "mute" => KeyCode::new(PAGE_CONSUMER, 0xE2),
        "playpause" => KeyCode::new(PAGE_CONSUMER, 0xCD),
        "next" => KeyCode::new(PAGE_CONSUMER, 0xB5),
        "prev" | "previous" => KeyCode::new(PAGE_CONSUMER, 0xB6),
        // The number pad ("kp" names: the shortcut syntax uses '+').
        "numlock" => KeyCode::kb(0x53),
        "kpdiv" => KeyCode::kb(0x54),
        "kpmul" => KeyCode::kb(0x55),
        "kpminus" => KeyCode::kb(0x56),
        "kpplus" => KeyCode::kb(0x57),
        "kpenter" => KeyCode::kb(0x58),
        "kpdot" => KeyCode::kb(0x63),
        "kp0" => KeyCode::kb(0x62),
        k if k.len() == 3 && k.starts_with("kp") && k.as_bytes()[2].is_ascii_digit() => {
            KeyCode::kb(0x59 + u16::from(k.as_bytes()[2] - b'1'))
        }
        _ => return None,
    })
}

/// Key presses for a shortcut such as "ctrl+c", "alt+tab" or "win" (modifiers held while the
/// last key is tapped). Nothing for a shortcut it doesn't know.
fn combo(spec: &str) -> Vec<InputEvent> {
    let mut mods = Vec::new();
    let mut key = None;
    for part in spec.split('+').map(|p| p.trim().to_ascii_lowercase()) {
        let m = match part.as_str() {
            "ctrl" | "control" => Some(hid::LEFT_CTRL),
            "alt" | "option" => Some(hid::LEFT_ALT),
            "shift" => Some(hid::LEFT_SHIFT),
            "win" | "cmd" | "meta" | "super" => Some(hid::LEFT_META),
            _ => None,
        };
        match m {
            Some(m) if key.is_none() => mods.push(m),
            _ => {
                let k = match part.as_str() {
                    p if p.chars().count() == 1 => p.chars().next().and_then(char_key).map(|k| k.0),
                    p => named_key(p),
                };
                match k {
                    Some(k) => key = Some(k),
                    None => return Vec::new(),
                }
            }
        }
    }
    let key_ev = |code, up| {
        InputEvent::Key(KeyEvent {
            code,
            up,
            repeat: false,
        })
    };
    // A lone modifier ("win") is tapped by itself.
    let (mods, key) = match key {
        Some(k) => (mods, k),
        None => match mods.pop() {
            Some(k) => (mods, k),
            None => return Vec::new(),
        },
    };
    let mut ev: Vec<InputEvent> = mods.iter().map(|&m| key_ev(m, false)).collect();
    ev.push(key_ev(key, false));
    ev.push(key_ev(key, true));
    ev.extend(mods.iter().rev().map(|&m| key_ev(m, true)));
    ev
}

fn tap(ev: &mut Vec<InputEvent>, code: KeyCode, shift: bool) {
    let key = |code, up| {
        InputEvent::Key(KeyEvent {
            code,
            up,
            repeat: false,
        })
    };
    if shift {
        ev.push(key(hid::LEFT_SHIFT, false));
    }
    ev.push(key(code, false));
    ev.push(key(code, true));
    if shift {
        ev.push(key(hid::LEFT_SHIFT, true));
    }
}

/// The key (and Shift) that types `c` on a US layout.
fn char_key(c: char) -> Option<(KeyCode, bool)> {
    if c.is_ascii_lowercase() || c.is_ascii_digit() {
        let b = c as u8;
        return hid::letter(b).or_else(|| hid::digit(b)).map(|k| (k, false));
    }
    if c.is_ascii_uppercase() {
        return hid::letter(c as u8).map(|k| (k, true));
    }
    let plain = |u| Some((KeyCode::kb(u), false));
    let shifted = |u| Some((KeyCode::kb(u), true));
    match c {
        ' ' => plain(0x2C),
        '\n' => Some((hid::ENTER, false)),
        '\t' => Some((hid::TAB, false)),
        '-' => plain(0x2D),
        '=' => plain(0x2E),
        '[' => plain(0x2F),
        ']' => plain(0x30),
        '\\' => plain(0x31),
        ';' => plain(0x33),
        '\'' => plain(0x34),
        '`' => plain(0x35),
        ',' => plain(0x36),
        '.' => plain(0x37),
        '/' => plain(0x38),
        '_' => shifted(0x2D),
        '+' => shifted(0x2E),
        '{' => shifted(0x2F),
        '}' => shifted(0x30),
        '|' => shifted(0x31),
        ':' => shifted(0x33),
        '"' => shifted(0x34),
        '~' => shifted(0x35),
        '<' => shifted(0x36),
        '>' => shifted(0x37),
        '?' => shifted(0x38),
        '!' => shifted(0x1E),
        '@' => shifted(0x1F),
        '#' => shifted(0x20),
        '$' => shifted(0x21),
        '%' => shifted(0x22),
        '^' => shifted(0x23),
        '&' => shifted(0x24),
        '*' => shifted(0x25),
        '(' => shifted(0x26),
        ')' => shifted(0x27),
        _ => None,
    }
}

/* ───────────────────────────── WebSocket ───────────────────────────── */

fn ws_accept(key: &str) -> String {
    use base64::Engine;
    let mut s = key.trim().as_bytes().to_vec();
    s.extend_from_slice(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    base64::engine::general_purpose::STANDARD.encode(sha1(&s))
}

/// A server frame (never masked).
fn ws_frame(op: u8, data: &[u8]) -> Vec<u8> {
    let mut f = vec![0x80 | op];
    match data.len() {
        n if n < 126 => f.push(n as u8),
        n if n <= u16::MAX as usize => {
            f.push(126);
            f.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            f.push(127);
            f.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    f.extend_from_slice(data);
    f
}

/// Read one client frame (masked). `None` at end of stream.
async fn read_frame<R: AsyncReadExt + Unpin>(r: &mut R) -> std::io::Result<Option<(u8, Vec<u8>)>> {
    let mut h = [0u8; 2];
    if r.read_exact(&mut h).await.is_err() {
        return Ok(None);
    }
    let op = h[0] & 0x0F;
    let masked = h[1] & 0x80 != 0;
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
    // Text messages are small; binary ones carry camera frames.
    if len > 1024 * 1024 || !masked {
        return Err(std::io::Error::other("bad frame"));
    }
    let mut mask = [0u8; 4];
    r.read_exact(&mut mask).await?;
    let mut data = vec![0u8; len as usize];
    r.read_exact(&mut data).await?;
    for (i, b) in data.iter_mut().enumerate() {
        *b ^= mask[i % 4];
    }
    Ok(Some((op, data)))
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 20];
    for (i, v) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_requests_share_one_answer() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let id = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string();
            let (tx, rx1) = tokio::sync::watch::channel(None);
            PENDING
                .lock()
                .unwrap()
                .get_or_insert_with(HashMap::new)
                .insert(id.clone(), (tx, Instant::now()));
            let rx2 = PENDING.lock().unwrap().as_ref().unwrap()[&id].0.subscribe();
            decide(&id, true);
            for mut rx in [rx1, rx2] {
                assert_eq!(*rx.wait_for(|a| a.is_some()).await.unwrap(), Some(true));
            }
        });
    }

    #[test]
    fn allowed_phones_are_recognised() {
        let dir = std::env::temp_dir().join(format!("flowkvm-phones-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let id = "0123456789abcdef0123456789abcdef";
        assert!(!trusted(&dir, id));
        save_phones(
            &dir,
            &[Phone {
                id: id.into(),
                name: "Pixel".into(),
            }],
        );
        assert!(trusted(&dir, id));
        assert_eq!(param(&format!("id={id}&name=Pixel%2010+Pro"), "id"), id);
        assert_eq!(param("id=x&name=Pixel%2010+Pro", "name"), "Pixel 10 Pro");
        forget(&dir, id);
        assert!(!trusted(&dir, id));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn shortcuts_hold_modifiers_around_the_key() {
        let ev = combo("ctrl+c");
        assert_eq!(ev.len(), 4);
        let InputEvent::Key(first) = ev[0] else {
            panic!()
        };
        assert_eq!(first.code, hid::LEFT_CTRL);
        assert!(!first.up);
        let InputEvent::Key(last) = ev[3] else {
            panic!()
        };
        assert_eq!(last.code, hid::LEFT_CTRL);
        assert!(last.up);
        assert_eq!(combo("win").len(), 2);
        assert_eq!(combo("alt+f4").len(), 4);
        assert_eq!(combo("volumeup").len(), 2);
        assert_eq!(special_key("PageDown"), Some(hid::PAGE_DOWN));
        assert_eq!(special_key("F5"), Some(KeyCode::kb(0x3E)));
        assert_eq!(special_key("kp1"), Some(KeyCode::kb(0x59)));
        assert_eq!(special_key("kp9"), Some(KeyCode::kb(0x61)));
        assert_eq!(special_key("kp0"), Some(KeyCode::kb(0x62)));
        assert_eq!(combo("ctrl+kpplus").len(), 4);
        assert_eq!(combo("alt+tab").len(), 4);
        assert!(combo("ctrl+nonsense").is_empty());
    }

    #[test]
    fn a_request_head_ends_at_the_blank_line() {
        assert!(!head_complete(b"GET / HTTP/1.1\r\nHost: x\r\n"));
        assert!(head_complete(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n"));
    }

    #[test]
    fn websocket_accept_matches_the_rfc_example() {
        assert_eq!(
            ws_accept("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[test]
    fn typed_characters_map_to_keys() {
        assert_eq!(char_key('a'), Some((hid::letter(b'A').unwrap(), false)));
        assert_eq!(char_key('A'), Some((hid::letter(b'A').unwrap(), true)));
        assert_eq!(char_key('@'), Some((KeyCode::kb(0x1F), true)));
        assert_eq!(char_key('é'), None);
    }
}
