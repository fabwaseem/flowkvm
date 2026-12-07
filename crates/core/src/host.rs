//! Host (director) networking: accept, handshake, per-session writer/reader, layout table.

use crate::config::{os_from_name, os_name, Config, MachinePlacement};
use crate::injector::InjectCmd;
use crate::platform::{Platform, RouterSink};
use crate::router::{Outgoing, RouterCommand, SESSION_QUEUE};
use crate::session::{host_handshake, HandshakeError, PairingWindow};
use crate::status::{ConnState, EngineEvent, LiveSession, StatusHub};
use crate::store::Store;
use crate::sync::{ClipboardSync, Control};
use flowkvm_networking::framed::{FrameReader, FrameWriter};
use flowkvm_networking::transport::{server_handshake, TlsListener};
use flowkvm_networking::{NetError, NetResult};
use flowkvm_protocol::{
    ClipboardUpdate, DisconnectReason, InputEvent, KeyCode, KeyEvent, Message, MonitorInfo, Os,
    PeerInfo, StateSnapshot, PROTOCOL_HID,
};
use flowkvm_screen_layout::{
    EdgeRef, Layout, LayoutOptions, MachineIdx, MachineScreens, Monitor, Rect, HOST,
};
use flowkvm_security::hex;
use flowkvm_state::{SeqVerdict, SequenceValidator};
use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

/// A remote machine known to the host layout.
#[derive(Debug, Clone)]
pub struct MachineEntry {
    pub machine_id: [u8; 16],
    pub name: String,
    pub monitors: Vec<MonitorInfo>,
    pub connected: bool,
    /// Its operating system, once it told us (PeerInfo).
    pub os: Option<Os>,
}

/// Physical pixels per coordinate unit on a monitor. Windows and Linux report physical
/// pixels (and move the pointer in them on every screen, whatever its scale); macOS reports
/// points, which are `backing scale` pixels each (2 on a Retina screen).
pub fn pixels_per_unit(os: Option<Os>, dpi: u16) -> f64 {
    if os == Some(Os::Macos) {
        (dpi.max(48) as f64) / 96.0
    } else {
        1.0
    }
}

/// Index 0 is the host; entry `i` has machine index `i + 1`.
#[derive(Debug, Default)]
pub struct MachineTable {
    pub host_monitors: Vec<MonitorInfo>,
    pub entries: Vec<MachineEntry>,
}

impl MachineTable {
    pub fn index_of(&self, id: &[u8; 16]) -> Option<MachineIdx> {
        self.entries
            .iter()
            .position(|e| &e.machine_id == id)
            .map(|p| (p + 1) as MachineIdx)
    }

    pub fn register(&mut self, id: [u8; 16], name: &str) -> MachineIdx {
        if let Some(i) = self.index_of(&id) {
            self.entries[i as usize - 1].name = name.to_string();
            return i;
        }
        self.entries.push(MachineEntry {
            machine_id: id,
            name: name.to_string(),
            monitors: Vec::new(),
            connected: false,
            os: None,
        });
        self.entries.len() as MachineIdx
    }

    pub fn entry_mut(&mut self, idx: MachineIdx) -> Option<&mut MachineEntry> {
        self.entries.get_mut((idx as usize).checked_sub(1)?)
    }

    pub fn name_of(&self, idx: MachineIdx, host_name: &str) -> String {
        if idx == HOST {
            host_name.to_string()
        } else {
            self.entries
                .get(idx as usize - 1)
                .map(|e| e.name.clone())
                .unwrap_or_default()
        }
    }

    fn to_screens(mons: &[MonitorInfo]) -> Vec<Monitor> {
        mons.iter().map(Monitor::from).collect()
    }

    /// Per-PC rules (edge rule, pointer and scroll tuning) by machine index. Index 0, this
    /// PC, gets the general edge rule for coming back.
    pub fn pc_rules(&self, cfg: &Config) -> crate::router::PcRules {
        let general = crate::config::PcSettings::default().rule(&cfg.input.edge);
        let mut rules = [general; crate::router::MAX_TARGETS];
        for (i, e) in self.entries.iter().enumerate() {
            let id = hex(&e.machine_id);
            if let (Some(slot), Some(pc)) = (
                rules.get_mut(i + 1),
                cfg.input.per_pc.iter().find(|p| p.machine_id == id),
            ) {
                *slot = pc.rule(&cfg.input.edge);
            }
        }
        rules
    }

    /// Build the router layout from live topology + saved placements.
    pub fn build_layout(&self, cfg: &Config) -> Layout {
        let opts = LayoutOptions {
            corner_dead_zone: cfg.input.corner_dead_zone_px.max(0),
            adjacency_tolerance: cfg.input.adjacency_tolerance_px.max(0),
            entry_inset: 1,
            cross_gaps: cfg.layout.cross_gaps,
        };
        // World units are the host's own coordinate units. A remote monitor is shown (and
        // moved across) at its size in physical pixels expressed in those units, so the
        // pointer moves pixel for pixel as it does between the host's own screens; a Mac's
        // points are converted to pixels (and back) on the way.
        let host_os = Some(Os::current());
        let host_unit = self
            .host_monitors
            .iter()
            .find(|m| m.primary)
            .or(self.host_monitors.first())
            .map(|m| pixels_per_unit(host_os, m.dpi))
            .unwrap_or(1.0);
        let mut machines = vec![MachineScreens {
            monitors: Self::to_screens(&self.host_monitors),
            offset: (0, 0),
        }];
        // World rects per remote machine, applied after all machines exist.
        let mut placed: Vec<Vec<Rect>> = vec![Vec::new()];
        let mut world_right = self
            .host_monitors
            .iter()
            .map(|m| m.x + m.width as i32)
            .max()
            .unwrap_or(0);
        let host_top = self
            .host_monitors
            .iter()
            .find(|m| m.primary)
            .map(|m| m.y)
            .unwrap_or(0);
        for e in &self.entries {
            let id = hex(&e.machine_id);
            let placement = cfg.layout.machines.iter().find(|p| p.machine_id == id);
            let monitors = if e.monitors.is_empty() {
                placement.map(|p| p.monitors.clone()).unwrap_or_default()
            } else {
                e.monitors.clone()
            };
            let os = e.os.or_else(|| {
                placement
                    .and_then(|p| p.os.as_deref())
                    .and_then(os_from_name)
            });
            let k = |m: &MonitorInfo| pixels_per_unit(os, m.dpi) / host_unit;
            let sc = |v: i32, k: f64| (v as f64 * k).round() as i32;
            let screens = MachineScreens {
                monitors: Self::to_screens(&monitors),
                offset: (0, 0),
            };
            // Where the machine's local origin sits in the world.
            let origin = match placement {
                Some(p) => (p.x, p.y),
                None => {
                    let b = screens.bounds().unwrap_or(Rect::new(0, 0, 0, 0));
                    let top = screens.primary().map(|p| p.rect.y).unwrap_or(b.y);
                    let k0 = monitors.first().map(k).unwrap_or(1.0);
                    (world_right - sc(b.x, k0), host_top - sc(top, k0))
                }
            };
            let rects: Vec<Rect> = monitors
                .iter()
                .map(|m| {
                    let k = k(m);
                    let size = (sc(m.width as i32, k).max(1), sc(m.height as i32, k).max(1));
                    let pos = placement
                        .and_then(|p| p.screens.iter().find(|s| s.monitor_id == m.id))
                        .map(|s| (s.x, s.y))
                        .unwrap_or((origin.0 + sc(m.x, k), origin.1 + sc(m.y, k)));
                    Rect::new(pos.0, pos.1, size.0, size.1)
                })
                .collect();
            if let Some(r) = rects.iter().map(|r| r.right()).max() {
                world_right = world_right.max(r);
            }
            machines.push(screens);
            placed.push(rects);
        }
        let edges: Vec<EdgeRef> = cfg
            .layout
            .disabled_edges
            .iter()
            .filter_map(|d| {
                let machine = if d.machine_id == "host" {
                    HOST
                } else {
                    self.entries
                        .iter()
                        .position(|e| hex(&e.machine_id) == d.machine_id)
                        .map(|p| (p + 1) as MachineIdx)?
                };
                Some(EdgeRef {
                    machine,
                    monitor_id: d.monitor_id.clone(),
                    side: d.side,
                })
            })
            .collect();
        let mut layout = Layout::new(machines, opts);
        for (m, rects) in placed.iter().enumerate() {
            for (i, r) in rects.iter().enumerate() {
                layout.place_monitor(m as MachineIdx, i, *r);
            }
        }
        layout.with_disabled_edges(&edges)
    }
}

/// Layout as shown in the arrangement editor.
#[derive(Debug, Clone, Serialize)]
pub struct LayoutMachineView {
    /// "host" for this machine, otherwise the hex machine id.
    pub id: String,
    pub name: String,
    pub is_host: bool,
    pub connected: bool,
    pub x: i32,
    pub y: i32,
    pub monitors: Vec<MonitorInfo>,
    /// Each monitor's rectangle in the world (same order as `monitors`).
    pub world: Vec<WorldRect>,
    /// "windows", "macos", "linux" when known.
    pub os: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct WorldRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// World position of machine `m`'s local origin (derived from its first monitor).
fn machine_origin(layout: &Layout, m: MachineIdx) -> Option<(i32, i32)> {
    let ms = layout.machine(m)?;
    let first = ms.monitors.first()?;
    let w = layout.world_rect(m, 0);
    let kx = w.w as f64 / first.rect.w.max(1) as f64;
    let ky = w.h as f64 / first.rect.h.max(1) as f64;
    Some((
        w.x - (first.rect.x as f64 * kx).round() as i32,
        w.y - (first.rect.y as f64 * ky).round() as i32,
    ))
}

fn world_rects(layout: &Layout, m: MachineIdx, n: usize) -> Vec<WorldRect> {
    (0..n)
        .filter(|_| layout.machine(m).is_some_and(|ms| ms.monitors.len() == n))
        .map(|i| {
            let r = layout.world_rect(m, i);
            WorldRect {
                x: r.x,
                y: r.y,
                w: r.w,
                h: r.h,
            }
        })
        .collect()
}

/// Machine id → (session id, control channel) of its current session.
pub type SessionControls = HashMap<[u8; 16], (u64, mpsc::Sender<Control>)>;

pub struct HostCtx {
    pub store: Arc<Store>,
    pub cfg: Arc<RwLock<Config>>,
    pub config_path: std::path::PathBuf,
    pub hub: Arc<StatusHub>,
    pub router: Arc<dyn RouterSink>,
    pub platform: Arc<dyn Platform>,
    pub pairing: Mutex<Option<PairingWindow>>,
    /// Last "unpaired device" notice per address.
    pub rejected: Mutex<std::collections::HashMap<std::net::IpAddr, std::time::Instant>>,
    pub machines: Mutex<MachineTable>,
    pub controls: Mutex<SessionControls>,
    pub clipboard: ClipboardSync,
    pub epoch: Instant,
    pub name: String,
    /// Pictures and files on the clipboard (second connection per client).
    pub transfers: Arc<crate::transfer::Transfers>,
    /// Network adapters of paired PCs, for Wake-on-LAN.
    pub wake: Arc<crate::wake::WakeBook>,
    /// Two-way control: plays input from a client whose own keyboard and mouse came over.
    pub reverse: Mutex<Option<crate::injector::InjectorThread>>,
    /// Who has the pointer here (two-way control hands it back when the client's mouse comes).
    pub router_state: Arc<crate::router::RouterShared>,
}

impl HostCtx {
    /// Rate limit for "unpaired device" notices (per address).
    pub fn should_notify_rejected(&self, ip: std::net::IpAddr) -> bool {
        let mut seen = self.rejected.lock();
        let now = std::time::Instant::now();
        seen.retain(|_, t| now.duration_since(*t) < Duration::from_secs(600));
        if seen.contains_key(&ip) {
            return false;
        }
        seen.insert(ip, now);
        true
    }

    pub fn rebuild_layout(&self) {
        let (layout, rules) = {
            let cfg = self.cfg.read();
            let t = self.machines.lock();
            (t.build_layout(&cfg), t.pc_rules(&cfg))
        };
        self.send_arrangements(&layout);
        self.router.send(RouterCommand::SetLayout(layout));
        self.router.send(RouterCommand::SetRules(Box::new(rules)));
        self.hub.emit(EngineEvent::Status);
    }

    /// Two-way control: tell each client that takes part where its screens are.
    fn send_arrangements(&self, layout: &Layout) {
        if !self.cfg.read().input.two_way {
            return;
        }
        let sessions = self.hub.sessions.read().clone();
        let t = self.machines.lock();
        let controls = self.controls.lock();
        for s in sessions
            .iter()
            .filter(|s| s.peer_can(flowkvm_protocol::caps::TWO_WAY))
        {
            let Some(idx) = t.index_of(&s.machine_id) else {
                continue;
            };
            let n = layout.machine(idx).map(|m| m.monitors.len()).unwrap_or(0);
            if n == 0 {
                continue;
            }
            let yours = (0..n)
                .map(|i| {
                    let r = layout.world_rect(idx, i);
                    (r.x, r.y, r.w, r.h)
                })
                .collect();
            if let Some((_, tx)) = controls.get(&s.machine_id) {
                let _ = tx.try_send(Control::Arrangement {
                    host: t.host_monitors.clone(),
                    yours,
                });
            }
        }
    }

    pub fn set_host_monitors(&self, m: Vec<MonitorInfo>) {
        *self.hub.local_monitors.write() = m.clone();
        self.machines.lock().host_monitors = m;
        self.rebuild_layout();
    }

    /// Known machines: paired clients (even offline) + connected ones.
    pub fn layout_view(&self) -> Vec<LayoutMachineView> {
        // Make sure every paired client has an index so it shows up in the editor.
        {
            let mut t = self.machines.lock();
            for p in self.store.peers() {
                if p.role == flowkvm_protocol::Role::Client {
                    t.register(p.machine_id, &p.name);
                }
            }
        }
        let cfg = self.cfg.read();
        let t = self.machines.lock();
        let layout = t.build_layout(&cfg);
        let mut out = vec![LayoutMachineView {
            id: "host".into(),
            name: self.name.clone(),
            is_host: true,
            connected: true,
            x: 0,
            y: 0,
            world: world_rects(&layout, HOST, t.host_monitors.len()),
            monitors: t.host_monitors.clone(),
            os: os_name(Os::current()),
        }];
        for (i, e) in t.entries.iter().enumerate() {
            let origin = machine_origin(&layout, (i + 1) as MachineIdx).unwrap_or_else(|| {
                cfg.layout
                    .machines
                    .iter()
                    .find(|p| p.machine_id == hex(&e.machine_id))
                    .map(|p| (p.x, p.y))
                    .unwrap_or((0, 0))
            });
            let id = hex(&e.machine_id);
            let monitors = if e.monitors.is_empty() {
                cfg.layout
                    .machines
                    .iter()
                    .find(|p| p.machine_id == id)
                    .map(|p| p.monitors.clone())
                    .unwrap_or_default()
            } else {
                e.monitors.clone()
            };
            let os = e.os.and_then(os_name).or_else(|| {
                cfg.layout
                    .machines
                    .iter()
                    .find(|p| p.machine_id == id)
                    .and_then(|p| p.os.as_deref())
                    .and_then(|s| os_from_name(s).and_then(os_name))
            });
            out.push(LayoutMachineView {
                world: world_rects(&layout, (i + 1) as MachineIdx, monitors.len()),
                id,
                name: e.name.clone(),
                is_host: false,
                connected: e.connected,
                x: origin.0,
                y: origin.1,
                monitors,
                os,
            });
        }
        out
    }

    pub fn broadcast(&self, c: Control) {
        for (_, tx) in self.controls.lock().values() {
            let _ = tx.try_send(c.clone());
        }
    }

    /// Ask one connected PC to show where its pointer is.
    pub fn tell(&self, id: [u8; 16], c: Control) {
        if let Some((_, tx)) = self.controls.lock().get(&id) {
            let _ = tx.try_send(c);
        }
    }

    /// Tell each connected PC whether the pointer is on it now (`on`: the PC that has it, or
    /// None for this one).
    pub fn tell_pointer(&self, on: Option<[u8; 16]>) {
        for (id, (_, tx)) in self.controls.lock().iter() {
            let _ = tx.try_send(Control::PointerHere(Some(*id) == on));
        }
    }

    /// Remember a machine's OS so its screens keep their size while it is offline.
    fn persist_os(&self, id: [u8; 16], os: Option<Os>) {
        let name = os.and_then(os_name).map(str::to_string);
        let hid = hex(&id);
        let mut cfg = self.cfg.write();
        if let Some(p) = cfg.layout.machines.iter_mut().find(|p| p.machine_id == hid) {
            if p.os != name {
                p.os = name;
                if let Err(e) = cfg.save(&self.config_path) {
                    tracing::warn!(error = %e, "failed to save layout");
                }
            }
        }
    }

    fn persist_monitors(&self, id: [u8; 16], monitors: &[MonitorInfo]) {
        let hid = hex(&id);
        let mut cfg = self.cfg.write();
        let changed = match cfg.layout.machines.iter_mut().find(|p| p.machine_id == hid) {
            Some(p) if p.monitors != monitors => {
                p.monitors = monitors.to_vec();
                true
            }
            Some(_) => false,
            None => {
                // First time: freeze the default placement so it doesn't move later.
                let t = self.machines.lock();
                let layout = t.build_layout(&cfg);
                let off = t
                    .index_of(&id)
                    .and_then(|i| layout.machine(i))
                    .map(|m| m.offset)
                    .unwrap_or((0, 0));
                let os = t
                    .index_of(&id)
                    .and_then(|i| t.entries.get(i as usize - 1))
                    .and_then(|e| e.os)
                    .and_then(os_name)
                    .map(str::to_string);
                // The world position of the machine's local origin.
                let origin = t
                    .index_of(&id)
                    .and_then(|i| machine_origin(&layout, i))
                    .unwrap_or(off);
                cfg.layout.machines.push(MachinePlacement {
                    machine_id: hid,
                    x: origin.0,
                    y: origin.1,
                    monitors: monitors.to_vec(),
                    os,
                    screens: Vec::new(),
                });
                true
            }
        };
        if changed {
            if let Err(e) = cfg.save(&self.config_path) {
                tracing::warn!(error = %e, "failed to save layout");
            }
        }
    }
}

/// Accept loop. Runs until aborted.
pub async fn run_host(ctx: Arc<HostCtx>, bind: SocketAddr) -> NetResult<()> {
    let server_cfg = flowkvm_security::server_config(&ctx.store.identity)
        .map_err(|e| NetError::Other(e.to_string()))?;
    let listener = match TlsListener::bind(bind, server_cfg, Duration::from_secs(5)).await {
        Ok(l) => l,
        Err(e) => {
            ctx.hub
                .set_state(ConnState::Error, flowkvm_networking::diagnose(&e));
            ctx.hub.set_error(format!("cannot listen on {bind}: {e}"));
            return Err(e);
        }
    };
    let addr = listener.local_addr()?;
    ctx.hub.conn.write().listen_address = addr.to_string();
    if ctx.hub.session_count() == 0 {
        ctx.hub.set_state(
            ConnState::Discovering,
            format!("Waiting for clients on {addr}"),
        );
    }
    tracing::info!(%addr, "host listening");
    loop {
        let (tcp, peer) = match listener.accept_tcp().await {
            Ok(x) => x,
            Err(e) => {
                tracing::warn!(error = %e, "accept failed");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let (acc, t) = listener.acceptor();
        let ctx = ctx.clone();
        tokio::spawn(async move {
            match server_handshake(acc, t, tcp, peer).await {
                Ok(conn) => {
                    let bulk = flowkvm_networking::transport::bulk_marker(conn.stream.get_ref().0);
                    let (r, w) = tokio::io::split(conn.stream);
                    handle_connection(
                        ctx,
                        FrameReader::new(r),
                        FrameWriter::new(w),
                        conn.peer_fingerprint,
                        peer,
                        conn.local_addr,
                        Some(Box::new(bulk)),
                    )
                    .await;
                }
                Err(e) => {
                    ctx.hub.diag.handshake_failures.inc();
                    tracing::debug!(%peer, error = %e, "tls handshake failed");
                }
            }
        });
    }
}

/// Handshake + session for one accepted connection (transport-agnostic for tests).
pub async fn handle_connection<R, W>(
    ctx: Arc<HostCtx>,
    mut r: FrameReader<R>,
    mut w: FrameWriter<W>,
    peer_fp: [u8; 32],
    peer: SocketAddr,
    local: SocketAddr,
    // Marks the connection as background traffic if it turns out to be for files.
    mark_bulk: Option<Box<dyn FnOnce() + Send>>,
) where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let hs = host_handshake(
        &mut r,
        &mut w,
        &peer_fp,
        &ctx.store,
        &ctx.pairing,
        &ctx.name,
        Duration::from_secs(10),
    )
    .await;
    let hs = match hs {
        Ok(h) => h,
        Err(e) => {
            ctx.hub.diag.handshake_failures.inc();
            tracing::info!(%peer, error = %e, "client handshake rejected");
            match e {
                HandshakeError::PairingFailed => {
                    ctx.hub
                        .set_error("Pairing failed: wrong code. Start pairing again.");
                }
                HandshakeError::NotPaired => {
                    // Usually a PC this one forgot, still retrying. FlowKVM 0.2+ drops the
                    // pairing on its side after this refusal; tell the user at most once per
                    // address every 10 minutes so an older version can't flood notifications.
                    if ctx.should_notify_rejected(peer.ip()) {
                        ctx.hub.emit(EngineEvent::Notice {
                            message: format!(
                                "A PC at {} tried to connect but isn't paired with this one. Connect it again from Home if you still use it.",
                                peer.ip()
                            ),
                        });
                    }
                }
                _ => {}
            }
            return;
        }
    };
    if hs.purpose == flowkvm_protocol::PURPOSE_TRANSFER {
        // Second connection from an authenticated client, for pictures and files. It never
        // becomes an input session.
        if let Some(mark) = mark_bulk {
            mark();
        }
        ctx.transfers
            .clone()
            .run_link(
                hs.peer.machine_id,
                hs.peer.name.clone(),
                &hs.peer_version,
                r,
                w,
            )
            .await;
        return;
    }
    if hs.newly_paired {
        ctx.hub.emit(EngineEvent::Paired {
            name: hs.peer.name.clone(),
        });
    }
    run_session(ctx, hs, r, w, peer, local).await;
}

async fn run_session<R, W>(
    ctx: Arc<HostCtx>,
    hs: crate::session::HandshakeOk,
    mut r: FrameReader<R>,
    mut w: FrameWriter<W>,
    peer: SocketAddr,
    local: SocketAddr,
) where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let sid = hs.session_id;
    let mid = hs.peer.machine_id;
    let name = hs.peer.name.clone();
    let idx = ctx.machines.lock().register(mid, &name);
    if let Some(e) = ctx.machines.lock().entry_mut(idx) {
        e.connected = true;
    }
    let (out_tx, mut out_rx) = mpsc::channel::<Outgoing>(SESSION_QUEUE);
    let (ctl_tx, mut ctl_rx) = mpsc::channel::<Control>(64);
    // Replace an older session from the same machine (duplicate connection / fast reconnect).
    if let Some((_, old)) = ctx.controls.lock().insert(mid, (sid, ctl_tx.clone())) {
        let _ = old.try_send(Control::Disconnect(DisconnectReason::Replaced));
    }
    let live = Arc::new(LiveSession {
        machine_id: mid,
        session_id: sid,
        name: name.clone(),
        peer_address: peer.to_string(),
        local_address: local.to_string(),
        since: Instant::now(),
        peer_version: hs.peer_version.clone(),
        rtt: flowkvm_diagnostics::LatencyWindow::new(256),
        client_stats: Mutex::new(Default::default()),
        peer_info: Mutex::new(None),
        device: Mutex::new(None),
        reverse_begun: Default::default(),
    });
    ctx.hub.add_session(live.clone());
    ctx.router.send(RouterCommand::TargetUp {
        idx,
        generation: sid,
        tx: out_tx,
    });
    ctx.rebuild_layout();
    ctx.hub.set_state(
        ConnState::Connected,
        format!("{} client(s) connected", ctx.hub.session_count()),
    );
    tracing::info!(%peer, %name, "client connected");

    let (hb_ms, timeout_ms) = {
        let c = ctx.cfg.read();
        (c.network.heartbeat_ms, c.network.session_timeout_ms)
    };
    let epoch = ctx.epoch;
    let hub = ctx.hub.clone();
    let protocol = hs.protocol;
    // Decided again when the client's PeerInfo arrives (its OS isn't known before).
    let swap_mode = ctx.cfg.read().input.ctrl_cmd_swap.clone();
    let swap = Arc::new(AtomicBool::new(should_swap_ctrl_cmd(&swap_mode, None)));
    let wswap = swap.clone();
    let mut my_info = local_peer_info(&*ctx.platform, true);
    if ctx.cfg.read().input.two_way {
        my_info.caps |= flowkvm_protocol::caps::TWO_WAY;
    }
    let wlive = live.clone();
    let rctl = ctl_tx.clone();
    let writer = async move {
        if protocol >= PROTOCOL_HID {
            w.push(&Message::PeerInfo(my_info));
            w.flush().await?;
        }
        let mut hb = tokio::time::interval(Duration::from_millis(hb_ms));
        hb.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut stamps: Vec<Instant> = Vec::with_capacity(256);
        let mut batch: Vec<crate::router::OutMsg> = Vec::with_capacity(256);
        loop {
            tokio::select! {
                biased;
                Some(first) = out_rx.recv() => {
                    // Drain everything already queued and send it as one batch: no added
                    // delay for a single event, fewer syscalls under 1-8 kHz polling.
                    stamps.clear();
                    batch.clear();
                    let swap = wswap.load(Relaxed);
                    batch.push(first.msg);
                    stamps.push(first.captured);
                    while let Ok(o) = out_rx.try_recv() {
                        batch.push(o.msg);
                        stamps.push(o.captured);
                        if stamps.len() >= 512 { break; }
                    }
                    // A backlog (after a Wi-Fi hiccup) holds positions that are already out
                    // of date: send only the newest of consecutive absolute moves, so the
                    // pointer jumps to where it should be instead of replaying the way there.
                    collapse_moves(&mut batch);
                    for o in &batch {
                        if let Some(m) = wire_message(o, protocol, swap) {
                            w.push(&m);
                        }
                    }
                    let bytes = w.buffered_bytes();
                    let n = w.flush().await?;
                    for s in &stamps {
                        hub.diag.capture_to_send.record_since(*s);
                    }
                    hub.diag.frames_sent.add(n as u64);
                    hub.diag.bytes_sent.add(bytes as u64);
                }
                Some(c) = ctl_rx.recv() => match c {
                    Control::Clipboard(text, html) => {
                        let c = match html {
                            Some(h) if wlive.peer_can(flowkvm_protocol::caps::RICH_TEXT) => ClipboardUpdate::rich(&text, &h),
                            _ => ClipboardUpdate::text(text),
                        };
                        w.push(&Message::ClipboardUpdate(c));
                        w.flush().await?;
                        hub.diag.clipboard_sent.inc();
                    }
                    Control::Disconnect(reason) => {
                        w.push(&Message::Disconnect(reason));
                        let _ = w.flush().await;
                        return Ok::<(), NetError>(());
                    }
                    Control::SwapRoles => {
                        w.push(&Message::SwapRoles);
                        w.flush().await?;
                    }
                    Control::DeviceStatus(d) => {
                        if wlive.peer_can(flowkvm_protocol::caps::DEVICE_STATUS) {
                            w.push(&Message::DeviceStatus(d));
                            w.flush().await?;
                        }
                    }
                    Control::Power(a) => {
                        if wlive.peer_can(power_cap(a)) {
                            w.push(&Message::Power(a));
                            w.flush().await?;
                        }
                    }
                    Control::LockScreen => {
                        if wlive.peer_can(flowkvm_protocol::caps::LOCK_SCREEN) {
                            w.push(&Message::LockScreen);
                            w.flush().await?;
                        }
                    }
                    Control::PeerInfo(info) => {
                        if protocol >= flowkvm_protocol::PROTOCOL_HID {
                            w.push(&Message::PeerInfo(info));
                            w.flush().await?;
                        }
                    }
                    Control::Setting(name, on) => {
                        if wlive.peer_can(flowkvm_protocol::caps::SETTINGS_SYNC) {
                            w.push(&Message::SettingSync { name, on });
                            w.flush().await?;
                        }
                    }
                    Control::Notify {
                        from,
                        app,
                        title,
                        body,
                    } => {
                        if wlive.peer_can(flowkvm_protocol::caps::NOTIFY) {
                            w.push(&Message::Notify {
                                from,
                                app,
                                title,
                                body,
                            });
                            w.flush().await?;
                        }
                    }
                    Control::FindPointer => {
                        if wlive.peer_can(flowkvm_protocol::caps::FIND_POINTER) {
                            w.push(&Message::FindPointer);
                            w.flush().await?;
                        }
                    }
                    Control::PointerHere(here) => {
                        if wlive.peer_can(flowkvm_protocol::caps::POINTER_HERE) {
                            w.push(&Message::PointerHere(here));
                            w.flush().await?;
                        }
                    }
                    Control::KeepAwake => {
                        if wlive.peer_can(flowkvm_protocol::caps::KEEP_AWAKE) {
                            w.push(&Message::KeepAwake);
                            w.flush().await?;
                        }
                    }
                    Control::Gamepad(g) => {
                        if wlive.peer_can(flowkvm_protocol::caps::GAMEPAD) {
                            w.push(&Message::Gamepad(g));
                            w.flush().await?;
                        }
                    }
                    Control::Arrangement { host, yours } => {
                        if wlive.peer_can(flowkvm_protocol::caps::TWO_WAY) {
                            w.push(&Message::Arrangement { host, yours });
                            w.flush().await?;
                        }
                    }
                    Control::Topology(_) | Control::Ack(_) => {}
                },
                _ = hb.tick() => {
                    w.push(&Message::Heartbeat { t_us: epoch.elapsed().as_micros() as u64 });
                    w.flush().await?;
                }
            }
        }
    };

    let rctx = ctx.clone();
    let (client_id, client_name) = (mid, name.clone());
    let rlive = live.clone();
    let reader = async move {
        let mut seq = SequenceValidator::new();
        seq.reset(sid);
        loop {
            let f = match tokio::time::timeout(Duration::from_millis(timeout_ms), r.read_frame())
                .await
            {
                Ok(f) => f?,
                Err(_) => {
                    rctx.hub.diag.session_timeouts.inc();
                    return Err(NetError::Timeout);
                }
            };
            rctx.hub.diag.frames_received.inc();
            match seq.check(f.session_id, f.seq) {
                SeqVerdict::Duplicate | SeqVerdict::WrongSession => {
                    rctx.hub.diag.stale_frames.inc();
                    continue;
                }
                _ => {}
            }
            match f.message {
                Message::HeartbeatAck { t_us, stats } => {
                    let now = rctx.epoch.elapsed().as_micros() as u64;
                    rlive.rtt.record_us(now.saturating_sub(t_us) as u32);
                    *rlive.client_stats.lock() = stats;
                }
                Message::ScreenTopology(mons) => {
                    if let Some(e) = rctx.machines.lock().entry_mut(idx) {
                        e.monitors = mons.clone();
                    }
                    rctx.persist_monitors(mid, &mons);
                    rctx.rebuild_layout();
                }
                Message::ClipboardUpdate(c) => {
                    rctx.hub.diag.clipboard_received.inc();
                    if rctx.cfg.read().clipboard.enabled {
                        if let Some((text, html)) = c.parts() {
                            rctx.hub.remember_clip(&text, &client_name);
                            rctx.clipboard.apply_remote(&*rctx.platform, text, html);
                        }
                    }
                }
                Message::Disconnect(reason) => {
                    if reason == DisconnectReason::UserRequested {
                        // Disconnected on that PC: it won't come back by itself.
                        rctx.hub.mark_disconnected(client_id);
                    }
                    if reason == DisconnectReason::Unpaired {
                        // The client forgot this PC: forget it here too.
                        let _ = rctx.store.remove_peer(&client_id);
                        rctx.hub.emit(EngineEvent::Notice {
                            message: format!("{client_name} removed this PC. Connect them again from Home to use it."),
                        });
                    }
                    return Ok(());
                }
                Message::SwapRoles => {
                    rctx.hub.emit(EngineEvent::SwapRequested {
                        machine_id: hex(&client_id),
                    });
                }
                Message::DeviceStatus(d) => {
                    rctx.wake.remember(&hex(&client_id), &d.macs);
                    rctx.hub.set_peer_device(sid, d);
                }
                Message::KeepAwake => crate::sync::keep_awake_for_peer(&rctx.hub, &rctx.platform),
                Message::SettingSync { name, on } => rctx.hub.emit(EngineEvent::PeerSetting {
                    name,
                    on,
                    peer: client_name.clone(),
                }),
                Message::LockScreen => {
                    crate::sync::lock_for_peer(&rctx.hub, &rctx.cfg, &rctx.platform)
                }
                Message::Notify {
                    from,
                    app,
                    title,
                    body,
                } => {
                    // The pointer may be on another connected PC: pass it on too.
                    for (id, (_, tx)) in rctx.controls.lock().iter() {
                        if *id != client_id {
                            let _ = tx.try_send(Control::Notify {
                                from: from.clone(),
                                app: app.clone(),
                                title: title.clone(),
                                body: body.clone(),
                            });
                        }
                    }
                    crate::sync::notification_for_peer(&rctx.hub, &rctx.cfg, from, app, title, body)
                }
                Message::Power(a) => {
                    // A connected PC asked for all PCs: the other connected PCs too.
                    let pass_on = if a == flowkvm_protocol::PowerAction::ScreenOff {
                        rctx.cfg.read().input.screens_off_together
                    } else {
                        rctx.cfg.read().input.accept_power_actions
                    };
                    if pass_on {
                        for (id, (_, tx)) in rctx.controls.lock().iter() {
                            if *id != client_id {
                                let _ = tx.try_send(Control::Power(a));
                            }
                        }
                    }
                    crate::sync::power_for_peer(
                        &rctx.hub,
                        &rctx.cfg,
                        &rctx.platform,
                        a,
                        &client_name,
                    )
                }
                Message::PeerInfo(info) => {
                    let two_way = info.caps & flowkvm_protocol::caps::TWO_WAY != 0;
                    swap.store(should_swap_ctrl_cmd(&swap_mode, Some(info.os)), Relaxed);
                    let os = (info.os != Os::Unknown).then_some(info.os);
                    if info.caps & flowkvm_protocol::caps::DEVICE_STATUS != 0 {
                        let _ = rctl
                            .try_send(Control::DeviceStatus(rctx.hub.local_device.read().clone()));
                    }
                    // Options that work across PCs are set here; the controlled PC follows.
                    if info.caps & flowkvm_protocol::caps::SETTINGS_SYNC != 0 {
                        let c = rctx.cfg.read().clone();
                        let names = crate::config::SHARED_SETTINGS
                            .iter()
                            .map(|(name, _)| *name)
                            .chain(crate::config::SYNCED_SETTINGS);
                        for name in names {
                            if let Some(on) = c.shared_setting(name) {
                                let _ = rctl.try_send(Control::Setting(name.to_string(), on));
                            }
                        }
                    }
                    if info.caps & flowkvm_protocol::caps::POINTER_HERE != 0 {
                        let here = *rctx.hub.pointer_on.read() == Some(client_id);
                        let _ = rctl.try_send(Control::PointerHere(here));
                    }
                    rctx.hub.set_peer_info(sid, info);
                    let changed = match rctx.machines.lock().entry_mut(idx) {
                        Some(e) if e.os != os => {
                            e.os = os;
                            true
                        }
                        _ => false,
                    };
                    if changed {
                        rctx.persist_os(mid, os);
                    }
                    if changed || two_way {
                        rctx.rebuild_layout();
                    }
                }
                Message::Error(e) => return Err(NetError::Other(e.message)),
                // Two-way control: the client's own keyboard and mouse, for this PC.
                msg @ (Message::MouseMove(_)
                | Message::MouseButton(_)
                | Message::MouseWheel(_)
                | Message::Key(_)
                | Message::ReleaseAll
                | Message::StateSnapshot(_)) => {
                    if rctx.cfg.read().input.two_way {
                        if matches!(msg, Message::Key(_)) {
                            rctx.hub.diag.two_way_keys_played.inc();
                        } else {
                            rctx.hub.diag.two_way_mouse_played.inc();
                        }
                        let mut rev = rctx.reverse.lock();
                        if rev.is_none() {
                            let watchdog =
                                Duration::from_millis(rctx.cfg.read().network.watchdog_ms);
                            if let Ok(t) = crate::injector::InjectorThread::spawn(
                                rctx.platform.input_sink(),
                                watchdog,
                            ) {
                                *rev = Some(t);
                            }
                        }
                        // The client's mouse took over: this PC's own pointer comes back here
                        // (otherwise it stays locked for the PC it was on, and the client's
                        // moves are held in place).
                        if rctx.router_state.owner.load(Relaxed) != flowkvm_state::LOCAL_OWNER {
                            rctx.router.send(RouterCommand::Yield);
                        }
                        if let Some(t) = rev.as_ref() {
                            let tx = t.sender();
                            if rlive.reverse_begun.swap(true, Relaxed) {
                                let _ = tx.try_send(InjectCmd::Frame {
                                    session: sid,
                                    seq: f.seq,
                                    msg,
                                    received: Instant::now(),
                                });
                            } else {
                                let _ = tx.send(InjectCmd::Begin(sid));
                                let _ = tx.try_send(InjectCmd::Frame {
                                    session: sid,
                                    seq: f.seq,
                                    msg,
                                    received: Instant::now(),
                                });
                            }
                        }
                    }
                    continue;
                }
                _ => {}
            }
            // Keeps the two-way watchdog fed while the connection is alive.
            if rlive.reverse_begun.load(Relaxed) {
                if let Some(t) = rctx.reverse.lock().as_ref() {
                    let _ = t.sender().try_send(InjectCmd::Seen {
                        session: sid,
                        seq: f.seq,
                    });
                }
            }
        }
    };

    let result = tokio::select! {
        r = reader => r,
        w = writer => w,
    };
    match &result {
        Ok(()) => tracing::info!(%name, "client disconnected"),
        Err(e) => tracing::info!(%name, error = %e, "client session ended"),
    }

    // Cleanup — only if we are still the current session for this machine.
    ctx.router.send(RouterCommand::TargetDown {
        idx,
        generation: sid,
    });
    let still_current = {
        let mut c = ctx.controls.lock();
        if c.get(&mid).is_some_and(|(s, _)| *s == sid) {
            c.remove(&mid);
            true
        } else {
            false
        }
    };
    if still_current {
        if let Some(e) = ctx.machines.lock().entry_mut(idx) {
            e.connected = false;
        }
    }
    if live.reverse_begun.load(Relaxed) {
        if let Some(t) = ctx.reverse.lock().as_ref() {
            let _ = t.sender().send(InjectCmd::End(sid));
        }
    }
    ctx.hub.remove_session(sid);
    ctx.rebuild_layout();
    let n = ctx.hub.session_count();
    if n == 0 {
        let addr = ctx.hub.conn.read().listen_address.clone();
        ctx.hub.set_state(
            ConnState::Discovering,
            format!("Waiting for clients on {addr}"),
        );
    } else {
        ctx.hub
            .set_state(ConnState::Connected, format!("{n} client(s) connected"));
    }
}

/// This PC's PeerInfo.
pub fn local_peer_info(platform: &dyn Platform, _host: bool) -> PeerInfo {
    let (mut caps, detail) = platform.capabilities();
    if platform.gamepads_available() {
        caps |= flowkvm_protocol::caps::GAMEPAD;
    }
    PeerInfo {
        os: Os::current(),
        caps: caps
            | flowkvm_protocol::caps::SWAP_ROLES
            | flowkvm_protocol::caps::DEVICE_STATUS
            | flowkvm_protocol::caps::LOCK_SCREEN
            | flowkvm_protocol::caps::RICH_TEXT
            | flowkvm_protocol::caps::KEEP_AWAKE
            | flowkvm_protocol::caps::SETTINGS_SYNC
            | flowkvm_protocol::caps::POINTER_HERE
            | flowkvm_protocol::caps::FIND_POINTER
            | flowkvm_protocol::caps::POWER
            | flowkvm_protocol::caps::SCREEN_OFF
            | flowkvm_protocol::caps::NOTIFY,
        detail,
    }
}

/// What a peer must announce to be sent `a`.
pub fn power_cap(a: flowkvm_protocol::PowerAction) -> u32 {
    if a == flowkvm_protocol::PowerAction::ScreenOff {
        flowkvm_protocol::caps::SCREEN_OFF
    } else {
        flowkvm_protocol::caps::POWER
    }
}

/// Keep only the last of each run of consecutive absolute pointer moves.
pub fn collapse_moves(batch: &mut Vec<crate::router::OutMsg>) {
    use crate::router::OutMsg;
    use flowkvm_protocol::MoveMode;
    let is_abs = |o: &OutMsg| matches!(o, OutMsg::Input(InputEvent::Move(m)) if m.mode == MoveMode::Absolute);
    let mut out = 0;
    for i in 0..batch.len() {
        if out > 0 && is_abs(&batch[i]) && is_abs(&batch[out - 1]) {
            batch[out - 1] = batch[i];
        } else {
            batch[out] = batch[i];
            out += 1;
        }
    }
    batch.truncate(out);
}

/// Whether keys sent to a peer running `peer_os` swap Ctrl with Cmd/Windows. In "auto" mode
/// they do when exactly one side is a Mac, so shortcuts keep working with the same fingers
/// (Ctrl+C here is Cmd+C there).
pub fn should_swap_ctrl_cmd(mode: &str, peer_os: Option<Os>) -> bool {
    match mode {
        "always" => true,
        "never" => false,
        _ => match peer_os {
            Some(peer) if peer != Os::Unknown => {
                (peer == Os::Macos) != (Os::current() == Os::Macos)
            }
            _ => false,
        },
    }
}

fn swap_ctrl_cmd(c: KeyCode) -> KeyCode {
    use flowkvm_protocol::keys::hid;
    match c {
        c if c == hid::LEFT_CTRL => hid::LEFT_META,
        c if c == hid::LEFT_META => hid::LEFT_CTRL,
        c if c == hid::RIGHT_CTRL => hid::RIGHT_META,
        c if c == hid::RIGHT_META => hid::RIGHT_CTRL,
        c => c,
    }
}

/// The frame to send for a queued router message, in the form this session's peer
/// understands. `None` means the peer can't receive it (it is skipped).
pub fn wire_message(o: &crate::router::OutMsg, protocol: u8, swap: bool) -> Option<Message> {
    use crate::router::OutMsg;
    let m = match o {
        OutMsg::Input(InputEvent::Key(k)) if swap => Message::Key(KeyEvent {
            code: swap_ctrl_cmd(k.code),
            ..*k
        }),
        OutMsg::Snapshot(s) if swap => {
            let mut out = StateSnapshot {
                buttons: s.buttons,
                ..Default::default()
            };
            for slot in s.slots() {
                if let Some(c) = KeyCode::from_slot(slot).map(swap_ctrl_cmd) {
                    out.set_slot(c.slot().unwrap_or(slot));
                }
            }
            Message::StateSnapshot(out)
        }
        o => o.to_message(),
    };
    m.for_protocol(protocol)
}

/// Host-side clipboard: local change → all clients.
pub fn on_local_clipboard(ctx: &HostCtx, text: String, html: Option<String>) {
    ctx.broadcast(Control::Clipboard(text, html));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(id: &str, x: i32, w: u32) -> MonitorInfo {
        MonitorInfo {
            id: id.into(),
            x,
            y: 0,
            width: w,
            height: 1080,
            dpi: 96,
            primary: x == 0,
        }
    }

    #[test]
    fn layout_table_places_new_machines_and_respects_saved_offsets() {
        let mut t = MachineTable {
            host_monitors: vec![mon("H1", 0, 1920), mon("H2", 1920, 1920)],
            entries: vec![],
        };
        let a = t.register([1; 16], "laptop");
        assert_eq!(a, 1);
        assert_eq!(t.register([1; 16], "laptop2"), 1, "same id keeps its index");
        t.entry_mut(a).unwrap().monitors = vec![mon("L", 0, 1920)];
        let cfg = Config::default();
        let l = t.build_layout(&cfg);
        assert_eq!(l.world_rect(1, 0), Rect::new(3840, 0, 1920, 1080));

        let mut cfg = Config::default();
        cfg.layout.machines.push(MachinePlacement {
            machine_id: hex(&[1; 16]),
            x: -1920,
            y: 0,
            monitors: vec![],
            os: None,
            screens: vec![],
        });
        cfg.layout.disabled_edges.push(crate::config::DisabledEdge {
            machine_id: "host".into(),
            monitor_id: "H1".into(),
            side: flowkvm_screen_layout::Side::Left,
        });
        let l = t.build_layout(&cfg);
        assert_eq!(l.world_rect(1, 0), Rect::new(-1920, 0, 1920, 1080));
        // left edge of H1 disabled → no transition there
        assert!(l.local_edge_transition(HOST, (1, 500), (0, 500)).is_none());
    }
}

#[cfg(test)]
mod wire_tests {
    use super::*;
    use crate::router::OutMsg;
    use flowkvm_protocol::keys::hid;

    #[test]
    fn old_peers_get_windows_codes_and_never_new_messages() {
        let k = OutMsg::Input(InputEvent::Key(KeyEvent::down(hid::LEFT)));
        match wire_message(&k, 1, false) {
            Some(Message::KeyV1(l)) => assert_eq!((l.scan, l.extended), (0x4B, true)),
            m => panic!("{m:?}"),
        }
        assert_eq!(wire_message(&OutMsg::LockState(1), 1, false), None);
        assert_eq!(
            wire_message(&OutMsg::LockState(1), 2, false),
            Some(Message::LockState(1))
        );
        assert_eq!(
            wire_message(&k, 2, false),
            Some(Message::Key(KeyEvent::down(hid::LEFT)))
        );
    }

    #[test]
    fn ctrl_and_cmd_swap_consistently_for_keys_and_snapshots() {
        let ctrl = OutMsg::Input(InputEvent::Key(KeyEvent::down(hid::LEFT_CTRL)));
        assert_eq!(
            wire_message(&ctrl, 2, true),
            Some(Message::Key(KeyEvent::down(hid::LEFT_META)))
        );
        let mut s = StateSnapshot::default();
        s.set_slot(hid::RIGHT_CTRL.slot().unwrap());
        s.set_slot(hid::letter(b'C').unwrap().slot().unwrap());
        match wire_message(&OutMsg::Snapshot(s), 2, true) {
            Some(Message::StateSnapshot(out)) => {
                assert!(out.contains_slot(hid::RIGHT_META.slot().unwrap()));
                assert!(!out.contains_slot(hid::RIGHT_CTRL.slot().unwrap()));
                assert!(out.contains_slot(hid::letter(b'C').unwrap().slot().unwrap()));
            }
            m => panic!("{m:?}"),
        }
    }

    #[test]
    fn backlog_keeps_only_the_newest_position() {
        use flowkvm_protocol::{MouseButton, MouseButtonEvent, MouseMove, MoveMode};
        let mv = |x| {
            OutMsg::Input(InputEvent::Move(MouseMove {
                mode: MoveMode::Absolute,
                x,
                y: 0,
            }))
        };
        let click = OutMsg::Input(InputEvent::Button(MouseButtonEvent {
            button: MouseButton::Left,
            down: true,
        }));
        let mut b = vec![mv(1), mv(2), mv(3), click, mv(4), mv(5)];
        collapse_moves(&mut b);
        // The click still happens at 3, then the pointer goes to 5.
        assert_eq!(b, vec![mv(3), click, mv(5)]);
    }

    #[test]
    fn auto_swap_only_between_mac_and_non_mac() {
        let here = Os::current();
        let other_mac = here != Os::Macos;
        assert_eq!(should_swap_ctrl_cmd("auto", Some(Os::Macos)), other_mac);
        assert!(!should_swap_ctrl_cmd("auto", Some(here)));
        assert!(!should_swap_ctrl_cmd("auto", None), "unknown peer: no swap");
        assert!(should_swap_ctrl_cmd("always", None));
        assert!(!should_swap_ctrl_cmd("never", Some(Os::Macos)));
    }
}

#[cfg(test)]
mod scale_tests {
    use super::*;

    fn mon(id: &str, x: i32, w: u32, h: u32, dpi: u16, primary: bool) -> MonitorInfo {
        MonitorInfo {
            id: id.into(),
            x,
            y: 0,
            width: w,
            height: h,
            dpi,
            primary,
        }
    }

    /// Screens are compared in physical pixels: a Mac's Retina screen (points) doubles, a
    /// Windows screen keeps its pixels whatever its scale setting.
    #[test]
    fn remote_screens_are_sized_in_physical_pixels() {
        let mut t = MachineTable {
            host_monitors: vec![mon("H", 0, 3840, 2160, 144, true)],
            entries: vec![],
        };
        let mac = t.register([2; 16], "mac");
        let e = t.entry_mut(mac).unwrap();
        e.monitors = vec![
            mon("ext", 0, 1920, 1080, 96, true),
            mon("retina", 1920, 1470, 956, 192, false),
        ];
        e.os = Some(Os::Macos);
        let win = t.register([3; 16], "pc");
        let e = t.entry_mut(win).unwrap();
        e.monitors = vec![mon("W", 0, 1920, 1080, 96, true)];
        e.os = Some(Os::Windows);
        let l = t.build_layout(&Config::default());
        if Os::current() == Os::Macos {
            return; // the host's own units differ there; covered on Windows and Linux
        }
        assert_eq!(
            (l.world_rect(mac, 0).w, l.world_rect(mac, 0).h),
            (1920, 1080)
        );
        assert_eq!(
            (l.world_rect(mac, 1).w, l.world_rect(mac, 1).h),
            (2940, 1912)
        );
        assert_eq!(
            (l.world_rect(win, 0).w, l.world_rect(win, 0).h),
            (1920, 1080)
        );
    }
}
