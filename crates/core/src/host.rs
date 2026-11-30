//! Host (director) networking: accept, handshake, per-session writer/reader, layout table.

use crate::config::{Config, MachinePlacement};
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
    EdgeRef, Layout, LayoutOptions, MachineIdx, MachineScreens, Monitor, HOST,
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

    /// Build the router layout from live topology + saved placements.
    pub fn build_layout(&self, cfg: &Config) -> Layout {
        let opts = LayoutOptions {
            corner_dead_zone: cfg.input.corner_dead_zone_px.max(0),
            adjacency_tolerance: cfg.input.adjacency_tolerance_px.max(0),
            entry_inset: 1,
        };
        let mut layout = Layout::new(
            vec![MachineScreens {
                monitors: Self::to_screens(&self.host_monitors),
                offset: (0, 0),
            }],
            opts,
        );
        let mut machines = vec![MachineScreens {
            monitors: Self::to_screens(&self.host_monitors),
            offset: (0, 0),
        }];
        for e in &self.entries {
            let id = hex(&e.machine_id);
            let placement = cfg.layout.machines.iter().find(|p| p.machine_id == id);
            let monitors = if e.monitors.is_empty() {
                placement.map(|p| p.monitors.clone()).unwrap_or_default()
            } else {
                e.monitors.clone()
            };
            let mut screens = MachineScreens {
                monitors: Self::to_screens(&monitors),
                offset: (0, 0),
            };
            screens.offset = match placement {
                Some(p) => (p.x, p.y),
                None => layout.default_offset(&screens),
            };
            machines.push(screens);
            layout = Layout::new(machines.clone(), opts);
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
        Layout::new(machines, opts).with_disabled_edges(&edges)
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
        let layout = {
            let cfg = self.cfg.read();
            self.machines.lock().build_layout(&cfg)
        };
        self.router.send(RouterCommand::SetLayout(layout));
        self.hub.emit(EngineEvent::Status);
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
            monitors: t.host_monitors.clone(),
        }];
        for (i, e) in t.entries.iter().enumerate() {
            let ms = layout.machine((i + 1) as MachineIdx);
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
            out.push(LayoutMachineView {
                id,
                name: e.name.clone(),
                is_host: false,
                connected: e.connected,
                x: ms.map(|m| m.offset.0).unwrap_or(0),
                y: ms.map(|m| m.offset.1).unwrap_or(0),
                monitors,
            });
        }
        out
    }

    pub fn broadcast(&self, c: Control) {
        for (_, tx) in self.controls.lock().values() {
            let _ = tx.try_send(c.clone());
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
                cfg.layout.machines.push(MachinePlacement {
                    machine_id: hid,
                    x: off.0,
                    y: off.1,
                    monitors: monitors.to_vec(),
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
                    let (r, w) = tokio::io::split(conn.stream);
                    handle_connection(
                        ctx,
                        FrameReader::new(r),
                        FrameWriter::new(w),
                        conn.peer_fingerprint,
                        peer,
                        conn.local_addr,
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
        ctx.transfers
            .clone()
            .run_link(hs.peer.machine_id, hs.peer.name.clone(), r, w)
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
    let my_info = local_peer_info(&*ctx.platform, true);
    let writer = async move {
        if protocol >= PROTOCOL_HID {
            w.push(&Message::PeerInfo(my_info));
            w.flush().await?;
        }
        let mut hb = tokio::time::interval(Duration::from_millis(hb_ms));
        hb.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut stamps: Vec<Instant> = Vec::with_capacity(256);
        loop {
            tokio::select! {
                biased;
                Some(first) = out_rx.recv() => {
                    // Drain everything already queued and send it as one batch: no added
                    // delay for a single event, fewer syscalls under 1-8 kHz polling.
                    stamps.clear();
                    let swap = wswap.load(Relaxed);
                    if let Some(m) = wire_message(&first.msg, protocol, swap) {
                        w.push(&m);
                    }
                    stamps.push(first.captured);
                    while let Ok(o) = out_rx.try_recv() {
                        if let Some(m) = wire_message(&o.msg, protocol, swap) {
                            w.push(&m);
                        }
                        stamps.push(o.captured);
                        if stamps.len() >= 512 { break; }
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
                    Control::Clipboard(text) => {
                        w.push(&Message::ClipboardUpdate(ClipboardUpdate { format: 1, data: text.into_bytes() }));
                        w.flush().await?;
                        hub.diag.clipboard_sent.inc();
                    }
                    Control::Disconnect(reason) => {
                        w.push(&Message::Disconnect(reason));
                        let _ = w.flush().await;
                        return Ok::<(), NetError>(());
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
                        if let Ok(text) = String::from_utf8(c.data) {
                            rctx.clipboard.apply_remote(&*rctx.platform, text);
                        }
                    }
                }
                Message::Disconnect(reason) => {
                    if reason == DisconnectReason::Unpaired {
                        // The client forgot this PC: forget it here too.
                        let _ = rctx.store.remove_peer(&client_id);
                        rctx.hub.emit(EngineEvent::Notice {
                            message: format!("{client_name} removed this PC. Connect them again from Home to use it."),
                        });
                    }
                    return Ok(());
                }
                Message::PeerInfo(info) => {
                    swap.store(should_swap_ctrl_cmd(&swap_mode, Some(info.os)), Relaxed);
                    rctx.hub.set_peer_info(sid, info);
                }
                Message::Error(e) => return Err(NetError::Other(e.message)),
                _ => {}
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
    let (caps, detail) = platform.capabilities();
    PeerInfo {
        os: Os::current(),
        caps,
        detail,
    }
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
pub fn on_local_clipboard(ctx: &HostCtx, text: String) {
    ctx.broadcast(Control::Clipboard(text));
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
        assert_eq!(l.machine(1).unwrap().offset, (3840, 0));

        let mut cfg = Config::default();
        cfg.layout.machines.push(MachinePlacement {
            machine_id: hex(&[1; 16]),
            x: -1920,
            y: 0,
            monitors: vec![],
        });
        cfg.layout.disabled_edges.push(crate::config::DisabledEdge {
            machine_id: "host".into(),
            monitor_id: "H1".into(),
            side: flowkvm_screen_layout::Side::Left,
        });
        let l = t.build_layout(&cfg);
        assert_eq!(l.machine(1).unwrap().offset, (-1920, 0));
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
