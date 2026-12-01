//! In-process loopback harness: a real host session and a real client session connected over
//! TCP + TLS 1.3 on 127.0.0.1, with the real router and injector thread. Only the OS edges are
//! replaced (no hooks, injected events are recorded with timestamps). Used by integration
//! tests and by `flowkvm-bench` to measure the software pipeline end to end.

use crate::client::{run_client, ClientCtx, PendingPair};
use crate::config::Config;
use crate::host::{handle_connection, HostCtx};
use crate::injector::{InjectorThread, InputSink};
use crate::platform::{FakePlatform, Platform, RouterSink};
use crate::router::{Router, RouterCommand, RouterIo, RouterOptions, RouterShared};
use crate::session::PairingWindow;
use crate::status::{ConnState, StatusHub};
use crate::store::Store;
use crate::sync::ClipboardSync;
use flowkvm_input_windows::RawMouse;
use flowkvm_networking::framed::{FrameReader, FrameWriter};
use flowkvm_networking::transport::{server_handshake, TlsListener};
use flowkvm_protocol::{InputEvent, MonitorInfo, MoveMode, Role};
use flowkvm_state::RemoteInputState;
use parking_lot::{Mutex, RwLock};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
pub struct HarnessIo(pub Arc<Mutex<(i32, i32)>>);
impl RouterIo for HarnessIo {
    fn set_cursor(&mut self, x: i32, y: i32) {
        *self.0.lock() = (x, y);
    }
}

pub struct HarnessRouter(pub Mutex<Router<HarnessIo>>);
impl RouterSink for HarnessRouter {
    fn send(&self, cmd: RouterCommand) {
        self.0.lock().handle(cmd);
    }
}

/// Records every injected event with the instant `SendInput` would have been called.
#[derive(Clone, Default)]
pub struct TimedSink {
    pub events: Arc<Mutex<Vec<(Instant, InputEvent)>>>,
}

impl InputSink for TimedSink {
    fn inject(&mut self, ev: &[InputEvent]) -> usize {
        let now = Instant::now();
        let mut v = self.events.lock();
        v.extend(ev.iter().map(|e| (now, *e)));
        ev.len()
    }
}

impl TimedSink {
    /// What would be physically held on the client right now.
    pub fn pressed(&self) -> RemoteInputState {
        let mut s = RemoteInputState::new();
        for (_, e) in self.events.lock().iter() {
            s.apply(e);
        }
        s
    }
}

#[derive(Debug, Clone)]
pub struct HarnessOptions {
    pub heartbeat_ms: u64,
    pub session_timeout_ms: u64,
    pub watchdog_ms: u64,
    pub host_monitor: (u32, u32),
    pub client_monitor: (u32, u32),
    /// Two-way control on both PCs.
    pub two_way: bool,
}

impl Default for HarnessOptions {
    fn default() -> Self {
        Self {
            heartbeat_ms: 50,
            session_timeout_ms: 500,
            watchdog_ms: 400,
            host_monitor: (2560, 1440),
            client_monitor: (1920, 1200),
            two_way: false,
        }
    }
}

pub struct Harness {
    pub router: Arc<HarnessRouter>,
    pub io: HarnessIo,
    pub shared: Arc<RouterShared>,
    pub host: Arc<HostCtx>,
    pub client: Arc<ClientCtx>,
    pub sink: TimedSink,
    pub injector: Option<InjectorThread>,
    pub host_store: Arc<Store>,
    pub client_store: Arc<Store>,
    /// Concrete fake platforms, to put pictures/files on each side's clipboard in tests.
    pub host_fake: Arc<FakePlatform>,
    pub client_fake: Arc<FakePlatform>,
    conns: Arc<Mutex<Vec<tokio::task::JoinHandle<()>>>>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
    homes: Vec<std::path::PathBuf>,
}

fn mon((w, h): (u32, u32)) -> MonitorInfo {
    MonitorInfo {
        id: "M1".into(),
        x: 0,
        y: 0,
        width: w,
        height: h,
        dpi: 96,
        primary: true,
    }
}

pub async fn wait_until(
    what: &str,
    timeout: Duration,
    mut f: impl FnMut() -> bool,
) -> Result<(), String> {
    let t = Instant::now();
    while !f() {
        if t.elapsed() > timeout {
            return Err(format!("timed out waiting for {what}"));
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    Ok(())
}

impl Harness {
    /// Start host + client, pair them and wait until the client topology reached the host.
    pub async fn start(o: HarnessOptions) -> Result<Self, String> {
        let tmp = |tag: &str| {
            std::env::temp_dir().join(format!("flowkvm-{tag}-{}", uuid::Uuid::new_v4()))
        };
        let (host_home, client_home) = (tmp("h"), tmp("c"));
        let host_store = Arc::new(Store::open(&host_home).map_err(|e| e.to_string())?);
        let client_store = Arc::new(Store::open(&client_home).map_err(|e| e.to_string())?);
        let host_fake = Arc::new(FakePlatform::new(vec![mon(o.host_monitor)]));
        let host_platform: Arc<dyn Platform> = host_fake.clone();
        let mut host_cfg = Config::default();
        host_cfg.network.heartbeat_ms = o.heartbeat_ms;
        host_cfg.network.session_timeout_ms = o.session_timeout_ms;
        host_cfg.input.two_way = o.two_way;
        let shared = Arc::new(RouterShared::default());
        let io = HarnessIo::default();
        let router = Arc::new(HarnessRouter(Mutex::new(Router::new(
            io.clone(),
            Default::default(),
            RouterOptions {
                sharing_enabled: true,
                switch_cooldown: Duration::ZERO,
                lock_while_button_held: true,
                mouse_mode: MoveMode::Absolute,
                hotkey: crate::hotkey::Hotkey::parse("Ctrl+Alt+Shift+F12").unwrap(),
                jump_modifiers: None,
                stay_hotkey: None,
                broadcast_hotkey: None,
                find_pointer: false,
                hot_corners: Default::default(),
                edge_hint: false,
            },
            shared.clone(),
            None,
        ))));
        let host_cfg = Arc::new(RwLock::new(host_cfg));
        let host_hub = Arc::new(StatusHub::new(Role::Host));
        let host_transfers = crate::transfer::Transfers::with_inbox(
            host_platform.clone(),
            host_hub.clone(),
            host_cfg.clone(),
            host_home.join("received"),
        );
        let host = Arc::new(HostCtx {
            wake: Arc::new(crate::wake::WakeBook::open(&host_home)),
            reverse: Mutex::new(None),
            router_state: Default::default(),
            transfers: host_transfers,
            store: host_store.clone(),
            cfg: host_cfg,
            config_path: host_home.join("config.toml"),
            hub: host_hub,
            router: router.clone(),
            platform: host_platform.clone(),
            pairing: Mutex::new(None),
            rejected: Default::default(),
            machines: Mutex::new(Default::default()),
            controls: Mutex::new(Default::default()),
            clipboard: ClipboardSync::default(),
            epoch: Instant::now(),
            name: "HOST".into(),
        });
        host.set_host_monitors(host_platform.monitors());
        let win = PairingWindow::new(Duration::from_secs(60));
        let code = win.normalized.clone();
        *host.pairing.lock() = Some(win);

        let listener = TlsListener::bind(
            "127.0.0.1:0".parse().unwrap(),
            flowkvm_security::server_config(&host_store.identity).map_err(|e| e.to_string())?,
            Duration::from_secs(5),
        )
        .await
        .map_err(|e| e.to_string())?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let conns: Arc<Mutex<Vec<tokio::task::JoinHandle<()>>>> = Arc::default();
        let mut tasks = Vec::new();
        {
            let host = host.clone();
            let conns = conns.clone();
            tasks.push(tokio::spawn(async move {
                while let Ok((tcp, peer)) = listener.accept_tcp().await {
                    let (acc, t) = listener.acceptor();
                    let host = host.clone();
                    let h = tokio::spawn(async move {
                        let Ok(c) = server_handshake(acc, t, tcp, peer).await else {
                            return;
                        };
                        let (r, w) = tokio::io::split(c.stream);
                        handle_connection(
                            host,
                            FrameReader::new(r),
                            FrameWriter::new(w),
                            c.peer_fingerprint,
                            peer,
                            c.local_addr,
                            None,
                        )
                        .await;
                    });
                    conns.lock().push(h);
                }
            }));
        }

        let mut client_cfg = Config {
            role: Role::Client,
            ..Default::default()
        };
        client_cfg.network.host_address = addr.to_string();
        client_cfg.network.discovery = false;
        client_cfg.network.heartbeat_ms = o.heartbeat_ms;
        client_cfg.network.session_timeout_ms = o.session_timeout_ms;
        client_cfg.input.two_way = o.two_way;
        let sink = TimedSink::default();
        let injector =
            InjectorThread::spawn(Box::new(sink.clone()), Duration::from_millis(o.watchdog_ms))
                .map_err(|e| e.to_string())?;
        let client_fake = Arc::new(FakePlatform::new(vec![mon(o.client_monitor)]));
        let client_platform: Arc<dyn Platform> = client_fake.clone();
        let client_cfg = Arc::new(RwLock::new(client_cfg));
        let client_hub = Arc::new(StatusHub::new(Role::Client));
        let client_transfers = crate::transfer::Transfers::with_inbox(
            client_platform.clone(),
            client_hub.clone(),
            client_cfg.clone(),
            client_home.join("received"),
        );
        let client = Arc::new(ClientCtx {
            wake: Arc::new(crate::wake::WakeBook::open(&client_home)),
            capture: Mutex::new(None),
            transfers: client_transfers,
            store: client_store.clone(),
            cfg: client_cfg,
            hub: client_hub,
            platform: client_platform,
            inject: injector.sender(),
            inject_stats: injector.stats.clone(),
            discovered: Default::default(),
            kick: tokio::sync::Notify::new(),
            pending_pair: Mutex::new(Some(PendingPair {
                code,
                target: None,
                expect_host: None,
            })),
            control: Mutex::new(None),
            clipboard: ClipboardSync::default(),
            epoch: Instant::now(),
            name: "CLIENT".into(),
            paused: std::sync::atomic::AtomicBool::new(false),
        });
        tasks.push(tokio::spawn(run_client(client.clone())));
        let h = Self {
            router,
            io,
            shared,
            host,
            client,
            sink,
            injector: Some(injector),
            host_store,
            client_store,
            host_fake,
            client_fake,
            conns,
            tasks,
            homes: vec![host_home, client_home],
        };
        wait_until("connection", Duration::from_secs(10), || {
            h.client.hub.conn.read().state == ConnState::Connected
        })
        .await?;
        wait_until("topology", Duration::from_secs(10), || {
            h.host
                .layout_view()
                .get(1)
                .is_some_and(|m| !m.monitors.is_empty())
        })
        .await?;
        Ok(h)
    }

    /// Move the host cursor across its right edge so the client becomes the owner.
    pub fn enter_remote(&self) -> Result<(), String> {
        let mut r = self.router.0.lock();
        let (w, h) = {
            let t = self.host.machines.lock();
            let m = &t.host_monitors[0];
            (m.width as i32, m.height as i32)
        };
        r.on_mouse(RawMouse::Move { x: w - 2, y: h / 2 });
        r.on_mouse(RawMouse::Move { x: w - 1, y: h / 2 });
        if r.owner() == 1 {
            Ok(())
        } else {
            Err("router did not switch to the client".into())
        }
    }

    /// Park point of the host cursor while remote (deltas are computed from it).
    pub fn park(&self) -> (i32, i32) {
        *self.io.0.lock()
    }

    /// Abruptly kill every host-side connection task (simulates a crash / cable pull).
    pub fn kill_connections(&self) {
        for h in self.conns.lock().drain(..) {
            h.abort();
        }
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
        self.kill_connections();
        self.injector.take();
        for h in &self.homes {
            let _ = std::fs::remove_dir_all(h);
        }
    }
}
