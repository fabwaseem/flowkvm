//! "Add a PC": serve the FlowKVM installer to other PCs on the local network.
//!
//! While the Add a PC dialog is open, a tiny HTTP server on TCP 47802 serves a download page and
//! the installer straight from this PC (no internet needed on either side). The installer comes
//! from the copy the NSIS installer leaves next to the app; development builds fetch the signed
//! release of the same version from GitHub once and verify its minisign signature. The server
//! closes with the dialog, or after 30 minutes without activity.
//!
//! Only GET requests for three fixed paths are answered; nothing is uploaded or executed.

use serde::Serialize;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

pub const SHARE_PORT: u16 = 47802;
const RELEASES: &str = "https://github.com/fabwaseem/flowkvm/releases/download";
const IDLE_STOP: Duration = Duration::from_secs(30 * 60);
const PAGE: &str = include_str!("share_page.html");
/// The app icon (lime tile): readable on light and dark pages alike.
const ICON: &str = include_str!("../../../../assets/brand/flowkvm-app-icon.svg");

#[derive(Debug, Clone, Serialize, Default)]
pub struct DownloadView {
    pub ip: String,
    /// Unix seconds.
    pub started: u64,
    pub sent: u64,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ShareState {
    pub active: bool,
    /// Getting the installer ready (development builds download it once).
    pub preparing: bool,
    pub port: u16,
    /// Links to open on the other PC, best first.
    pub urls: Vec<String>,
    pub version: String,
    pub size: u64,
    pub error: Option<String>,
    pub downloads: Vec<DownloadView>,
}

struct Running {
    task: tauri::async_runtime::JoinHandle<()>,
}

#[derive(Default)]
pub struct Share {
    state: Mutex<ShareState>,
    running: Mutex<Option<Running>>,
    last_activity: Mutex<Option<Instant>>,
}

impl Share {
    pub fn state(&self) -> ShareState {
        self.state.lock().unwrap().clone()
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn update(app: &AppHandle, f: impl FnOnce(&mut ShareState)) {
    let s = app.state::<Share>();
    let snap = {
        let mut st = s.state.lock().unwrap();
        f(&mut st);
        st.clone()
    };
    let _ = app.emit("share-state", &snap);
}

/// Private IPv4 addresses of this PC, most likely LAN address first.
fn lan_addresses(app: &AppHandle) -> Vec<Ipv4Addr> {
    let mut v: Vec<Ipv4Addr> = app
        .state::<crate::AppState>()
        .engine
        .status()
        .interfaces
        .into_iter()
        .map(|i| i.ip)
        .filter(|ip| ip.is_private())
        .collect();
    // 192.168.x.x is the usual home LAN; virtual adapters (Hyper-V, WSL, Docker) tend to use
    // 172.16/12, so rank them last.
    v.sort_by_key(|ip| match ip.octets() {
        [192, 168, ..] => 0,
        [10, ..] => 1,
        _ => 2,
    });
    v.dedup();
    v
}

/// Start serving (idempotent). Returns the state with the links to show.
pub async fn start(app: &AppHandle) -> Result<ShareState, String> {
    let share = app.state::<Share>();
    if share.running.lock().unwrap().is_some() {
        return Ok(share.state());
    }
    let version = app.package_info().version.to_string();
    update(app, |s| {
        *s = ShareState {
            preparing: true,
            version: version.clone(),
            port: SHARE_PORT,
            ..Default::default()
        };
    });
    let installer = match installer_path(app, &version).await {
        Ok(p) => p,
        Err(e) => {
            update(app, |s| {
                s.preparing = false;
                s.error = Some(e.clone());
            });
            return Err(e);
        }
    };
    let size = std::fs::metadata(&installer)
        .map(|m| m.len())
        .map_err(|e| e.to_string())?;
    let listener = TcpListener::bind(SocketAddr::new(
        IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        SHARE_PORT,
    ))
    .await
    .map_err(|e| {
        let msg = format!("Couldn't open port {SHARE_PORT}: {e}");
        update(app, |s| {
            s.preparing = false;
            s.error = Some(msg.clone());
        });
        msg
    })?;
    let urls: Vec<String> = lan_addresses(app)
        .into_iter()
        .map(|ip| format!("http://{ip}:{SHARE_PORT}"))
        .collect();
    let host_name = app.state::<crate::AppState>().engine.status().machine_name;
    let ctx = Arc::new(Ctx {
        app: app.clone(),
        installer,
        version: version.clone(),
        size,
        host_name,
    });
    *share.last_activity.lock().unwrap() = Some(Instant::now());
    let task = tauri::async_runtime::spawn(serve(listener, ctx));
    *share.running.lock().unwrap() = Some(Running { task });
    update(app, |s| {
        s.active = true;
        s.preparing = false;
        s.urls = urls;
        s.size = size;
        s.error = None;
    });
    tracing::info!(
        port = SHARE_PORT,
        "sharing the installer on the local network"
    );
    // Close after a long quiet period, in case the dialog was left open.
    let app2 = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            let s = app2.state::<Share>();
            if s.running.lock().unwrap().is_none() {
                break;
            }
            let idle = s
                .last_activity
                .lock()
                .unwrap()
                .is_none_or(|t| t.elapsed() > IDLE_STOP);
            if idle {
                stop(&app2);
                break;
            }
        }
    });
    Ok(share.state())
}

pub fn stop(app: &AppHandle) {
    let share = app.state::<Share>();
    if let Some(r) = share.running.lock().unwrap().take() {
        r.task.abort();
        tracing::info!("stopped sharing the installer");
    }
    update(app, |s| {
        s.active = false;
        s.preparing = false;
    });
}

/* ───────────────────────────── Installer ───────────────────────────── */

/// The installer for this exact version: next to the app (installed builds) or a verified
/// download from GitHub cached in the app's data folder (development builds).
async fn installer_path(app: &AppHandle, version: &str) -> Result<PathBuf, String> {
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    {
        let p = dir.join("FlowKVM-setup.exe");
        if p.is_file() {
            return Ok(p);
        }
    }
    let cache_dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("installer");
    let name = format!("FlowKVM_{version}_x64-setup.exe");
    let cached = cache_dir.join(&name);
    if cached.is_file() {
        return Ok(cached);
    }
    tracing::info!(%version, "no local installer; downloading the signed release");
    // reqwest is built without a default TLS provider (shared with the updater): use ring.
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|e| e.to_string())?;
    let url = format!("{RELEASES}/v{version}/{name}");
    let get = |u: String| {
        let client = client.clone();
        async move {
            let r = client
                .get(&u)
                .send()
                .await
                .and_then(|r| r.error_for_status())
                .map_err(|e| {
                    format!("Couldn't download the installer for version {version}: {e}")
                })?;
            r.bytes()
                .await
                .map_err(|e| format!("Couldn't download the installer: {e}"))
        }
    };
    let bytes = get(url.clone()).await?;
    let sig = get(format!("{url}.sig")).await?;
    verify(app, &bytes, &sig)?;
    std::fs::create_dir_all(&cache_dir).map_err(|e| e.to_string())?;
    let tmp = cache_dir.join(format!("{name}.part"));
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &cached).map_err(|e| e.to_string())?;
    Ok(cached)
}

/// Check the release signature with the same key the updater trusts.
fn verify(app: &AppHandle, data: &[u8], sig_file: &[u8]) -> Result<(), String> {
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD;
    let pubkey_b64 = app
        .config()
        .plugins
        .0
        .get("updater")
        .and_then(|u| u.get("pubkey"))
        .and_then(|v| v.as_str())
        .ok_or("updater public key missing")?;
    let decode = |s: &[u8]| -> Result<String, String> {
        let raw = b64
            .decode(
                s.iter()
                    .copied()
                    .filter(|c| !c.is_ascii_whitespace())
                    .collect::<Vec<_>>(),
            )
            .map_err(|e| e.to_string())?;
        String::from_utf8(raw).map_err(|e| e.to_string())
    };
    let pk = minisign_verify::PublicKey::decode(&decode(pubkey_b64.as_bytes())?)
        .map_err(|e| e.to_string())?;
    let sig = minisign_verify::Signature::decode(&decode(sig_file)?).map_err(|e| e.to_string())?;
    pk.verify(data, &sig, true)
        .map_err(|_| "the downloaded installer failed its signature check".to_string())
}

/* ───────────────────────────── HTTP ───────────────────────────── */

struct Ctx {
    app: AppHandle,
    installer: PathBuf,
    version: String,
    size: u64,
    host_name: String,
}

async fn serve(listener: TcpListener, ctx: Arc<Ctx>) {
    loop {
        let Ok((stream, peer)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        let ctx = ctx.clone();
        tauri::async_runtime::spawn(async move {
            let _ = handle(stream, peer, &ctx).await;
        });
    }
}

async fn handle(mut s: TcpStream, peer: SocketAddr, ctx: &Ctx) -> std::io::Result<()> {
    let _ = s.set_nodelay(true);
    // Read the request head (at most 8 KB, 10 s).
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let read = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let n = s.read(&mut chunk).await?;
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
            if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 8192 {
                break;
            }
        }
        Ok::<_, std::io::Error>(())
    })
    .await;
    if read.is_err() {
        return Ok(());
    }
    let head = String::from_utf8_lossy(&buf);
    let mut parts = head.lines().next().unwrap_or_default().split_whitespace();
    let method = parts.next().unwrap_or_default();
    let path = parts.next().unwrap_or("/").split('?').next().unwrap_or("/");
    let head_only = method == "HEAD";
    if method != "GET" && !head_only {
        return respond(
            &mut s,
            "405 Method Not Allowed",
            "text/plain",
            b"",
            false,
            &[],
        )
        .await;
    }
    *ctx.app.state::<Share>().last_activity.lock().unwrap() = Some(Instant::now());
    match path {
        "/" | "/index.html" => {
            let user_agent = head
                .lines()
                .find(|l| l.to_ascii_lowercase().starts_with("user-agent:"))
                .unwrap_or_default()
                .to_ascii_lowercase();
            let html = page(ctx, visitor_os(&user_agent));
            respond(
                &mut s,
                "200 OK",
                "text/html; charset=utf-8",
                html.as_bytes(),
                head_only,
                &[],
            )
            .await
        }
        "/favicon.svg" | "/favicon.ico" => {
            respond(
                &mut s,
                "200 OK",
                "image/svg+xml",
                ICON.as_bytes(),
                head_only,
                &[],
            )
            .await
        }
        "/download" | "/FlowKVM-setup.exe" => send_installer(&mut s, peer, ctx, head_only).await,
        _ => {
            respond(
                &mut s,
                "404 Not Found",
                "text/plain",
                b"Not found",
                head_only,
                &[],
            )
            .await
        }
    }
}

async fn respond(
    s: &mut TcpStream,
    status: &str,
    ctype: &str,
    body: &[u8],
    head_only: bool,
    extra: &[(&str, String)],
) -> std::io::Result<()> {
    let mut h = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in extra {
        h.push_str(&format!("{k}: {v}\r\n"));
    }
    h.push_str("\r\n");
    s.write_all(h.as_bytes()).await?;
    if !head_only {
        s.write_all(body).await?;
    }
    s.flush().await?;
    s.shutdown().await
}

async fn send_installer(
    s: &mut TcpStream,
    peer: SocketAddr,
    ctx: &Ctx,
    head_only: bool,
) -> std::io::Result<()> {
    let name = format!("FlowKVM_{}_x64-setup.exe", ctx.version);
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.microsoft.portable-executable\r\nContent-Length: {}\r\nContent-Disposition: attachment; filename=\"{name}\"\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        ctx.size
    );
    s.write_all(head.as_bytes()).await?;
    if head_only {
        return s.shutdown().await;
    }
    let ip = peer.ip().to_string();
    let started = now_secs();
    update(&ctx.app, |st| {
        st.downloads.retain(|d| !(d.ip == ip && !d.done));
        st.downloads.push(DownloadView {
            ip: ip.clone(),
            started,
            sent: 0,
            done: false,
        });
    });
    let mut f = tokio::fs::File::open(&ctx.installer).await?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut sent: u64 = 0;
    let mut last = Instant::now();
    let result: std::io::Result<()> = async {
        loop {
            let n = f.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            s.write_all(&buf[..n]).await?;
            sent += n as u64;
            if last.elapsed() > Duration::from_millis(250) {
                last = Instant::now();
                *ctx.app.state::<Share>().last_activity.lock().unwrap() = Some(Instant::now());
                let (ip, sent) = (ip.clone(), sent);
                update(&ctx.app, |st| {
                    if let Some(d) = st
                        .downloads
                        .iter_mut()
                        .rev()
                        .find(|d| d.ip == ip && d.started == started)
                    {
                        d.sent = sent;
                    }
                });
            }
        }
        s.flush().await?;
        s.shutdown().await
    }
    .await;
    let done = result.is_ok() && sent == ctx.size;
    update(&ctx.app, |st| {
        if let Some(d) = st
            .downloads
            .iter_mut()
            .rev()
            .find(|d| d.ip == ip && d.started == started)
        {
            d.sent = sent;
            d.done = done;
        }
        // A cancelled download is dropped from the list.
        if !done {
            st.downloads
                .retain(|d| !(d.ip == ip && d.started == started));
        }
    });
    if done {
        tracing::info!(%ip, "installer downloaded");
    }
    result
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VisitorOs {
    Windows,
    Mac,
    Linux,
}

/// Which installer the visiting browser needs (Windows when unsure: it's served locally).
fn visitor_os(user_agent: &str) -> VisitorOs {
    let ua = user_agent.to_ascii_lowercase();
    if ua.contains("windows") {
        VisitorOs::Windows
    } else if ua.contains("macintosh") || ua.contains("mac os x") {
        VisitorOs::Mac
    } else if ua.contains("linux") && !ua.contains("android") {
        VisitorOs::Linux
    } else {
        VisitorOs::Windows
    }
}

fn page(ctx: &Ctx, os: VisitorOs) -> String {
    let show = |o: VisitorOs| if os == o { "" } else { "hidden" };

    let mb = format!("{:.1} MB", ctx.size as f64 / 1_048_576.0);
    PAGE.replace("{{host}}", &esc(&ctx.host_name))
        .replace("{{version}}", &esc(&ctx.version))
        .replace("{{size}}", &mb)
        .replace("{{icon}}", ICON)
        .replace("{{show_windows}}", show(VisitorOs::Windows))
        .replace("{{show_mac}}", show(VisitorOs::Mac))
        .replace("{{show_linux}}", show(VisitorOs::Linux))
        .replace(
            "{{release_url}}",
            &format!(
                "https://github.com/fabwaseem/flowkvm/releases/tag/v{}",
                esc(&ctx.version)
            ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visitor_os_from_user_agent() {
        let win = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0";
        let mac =
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 Safari/605.1.15";
        let linux = "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0";
        let android = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 Mobile";
        assert!(visitor_os(win) == VisitorOs::Windows);
        assert!(visitor_os(mac) == VisitorOs::Mac);
        assert!(visitor_os(linux) == VisitorOs::Linux);
        assert!(
            visitor_os(android) == VisitorOs::Windows,
            "phones get the default page"
        );
    }
}
