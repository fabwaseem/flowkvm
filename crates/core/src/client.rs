//! Client (receiver) networking: discovery, connection manager with backoff, session I/O.
//! Input frames are forwarded to the injector thread; nothing here touches SendInput.

use crate::config::{Config, DEFAULT_PORT};
use crate::injector::{InjectCmd, InjectStats};
use crate::nearby::{Discovered, DiscoveredMap};
use crate::platform::Platform;
use crate::session::{client_handshake, client_handshake_for, HandshakeError};
use crate::status::{ConnState, EngineEvent, LiveSession, StatusHub};
use crate::store::Store;
use crate::sync::{ClipboardSync, Control};
use crate::transfer::{peer_supports_transfer, Transfers};
use crossbeam_channel::{Sender, TrySendError};
use flowkvm_networking::backoff::Backoff;
use flowkvm_networking::discovery::BeaconRole;
use flowkvm_networking::framed::{FrameReader, FrameWriter};
use flowkvm_networking::transport::{TcpTlsTransport, Transport};
use flowkvm_networking::{diagnose, NetError};
use flowkvm_protocol::{ClipboardUpdate, DisconnectReason, Message, Role, PURPOSE_TRANSFER};
use parking_lot::{Mutex, RwLock};
use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, Notify};

#[derive(Debug, Clone)]
pub struct PendingPair {
    /// Normalized code.
    pub code: String,
    /// Specific host to pair with; `None` = manual address or the only discovered host.
    pub target: Option<SocketAddr>,
    /// One-click invites: the host must present this certificate.
    pub expect_host: Option<[u8; 32]>,
}

pub struct ClientCtx {
    pub store: Arc<Store>,
    pub cfg: Arc<RwLock<Config>>,
    pub hub: Arc<StatusHub>,
    pub platform: Arc<dyn Platform>,
    pub inject: Sender<InjectCmd>,
    pub inject_stats: Arc<InjectStats>,
    pub discovered: DiscoveredMap,
    pub kick: Notify,
    pub pending_pair: Mutex<Option<PendingPair>>,
    pub control: Mutex<Option<mpsc::Sender<Control>>>,
    pub clipboard: ClipboardSync,
    pub epoch: Instant,
    pub name: String,
    /// Set to stop reconnecting until the user asks (manual disconnect).
    pub paused: std::sync::atomic::AtomicBool,
    /// Pictures and files on the clipboard (second connection).
    pub transfers: Arc<Transfers>,
    /// Network adapters of paired PCs, for Wake-on-LAN.
    pub wake: Arc<crate::wake::WakeBook>,
    /// Two-way control: this PC's own keyboard and mouse, captured for the host.
    pub capture: Mutex<Option<TwoWay>>,
}

impl ClientCtx {
    pub fn send_control(&self, c: Control) {
        if let Some(tx) = self.control.lock().as_ref() {
            let _ = tx.try_send(c);
        }
    }

    fn manual_address(&self) -> Option<SocketAddr> {
        let cfg = self.cfg.read();
        parse_host_address(&cfg.network.host_address, cfg.network.port)
    }

    /// Pick where to connect next.
    fn choose_target(&self, pairing: Option<&PendingPair>) -> Option<SocketAddr> {
        if let Some(t) = pairing.and_then(|p| p.target) {
            return Some(t);
        }
        if let Some(a) = self.manual_address() {
            return Some(a);
        }
        let d = self.discovered.lock();
        let fresh = |x: &&Discovered| {
            x.last_seen.elapsed() < Duration::from_secs(30)
                && x.beacon.role == BeaconRole::Host
                && x.beacon.tcp_port != 0
        };
        // Prefer a paired host whose beacon fingerprint matches what we pinned.
        let paired = d
            .values()
            .filter(fresh)
            .filter(|x| {
                self.store
                    .find_by_machine(&x.beacon.machine_id)
                    .is_some_and(|p| p.role == Role::Host && p.fingerprint == x.beacon.fingerprint)
            })
            .max_by_key(|x| x.last_seen)
            .map(|x| x.addr);
        if paired.is_some() {
            return paired;
        }
        if pairing.is_some() {
            let all: Vec<_> = d.values().filter(fresh).collect();
            if all.len() == 1 {
                return Some(all[0].addr);
            }
        }
        None
    }
}

pub fn parse_host_address(s: &str, default_port: u16) -> Option<SocketAddr> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(a) = s.parse::<SocketAddr>() {
        return Some(a);
    }
    let port = if default_port == 0 {
        DEFAULT_PORT
    } else {
        default_port
    };
    if let Ok(ip) = s.parse::<std::net::IpAddr>() {
        return Some(SocketAddr::new(ip, port));
    }
    // Host name, optionally with a port ("desk.tailnet.ts.net:47800"); resolved synchronously,
    // only from the connection manager.
    let (name, port) = match s.rsplit_once(':') {
        Some((n, p)) if !n.contains(':') && p.parse::<u16>().is_ok() => {
            (n, p.parse().unwrap_or(port))
        }
        _ => (s, port),
    };
    (name, port).to_socket_addrs().ok()?.next()
}

#[cfg(test)]
mod address_tests {
    use super::parse_host_address;

    #[test]
    fn addresses_with_and_without_ports() {
        assert_eq!(parse_host_address("10.0.0.5", 47800).unwrap().port(), 47800);
        assert_eq!(
            parse_host_address("10.0.0.5:9000", 47800).unwrap().port(),
            9000
        );
        assert_eq!(
            parse_host_address("localhost:9001", 47800).unwrap().port(),
            9001
        );
        assert_eq!(
            parse_host_address("localhost", 47800).unwrap().port(),
            47800
        );
        assert!(parse_host_address("", 47800).is_none());
    }
}

/// Diagnostics: what two-way control sends.
fn count_two_way(hub: &StatusHub, m: &crate::router::OutMsg) {
    if let crate::router::OutMsg::Input(e) = m {
        match e {
            flowkvm_protocol::InputEvent::Key(_) => hub.diag.two_way_keys_sent.inc(),
            _ => hub.diag.two_way_mouse_sent.inc(),
        }
    }
}

/// This PC's own capture while two-way control is on.
pub struct TwoWay {
    pub sink: Arc<dyn crate::platform::RouterSink>,
    pub state: Arc<crate::router::RouterShared>,
}

/// Two-way control: capture this PC's own keyboard and mouse with a router of its own, whose
/// one target is the host (arranged as the host arranged the two PCs).
fn start_two_way(
    ctx: &Arc<ClientCtx>,
    sid: u64,
    host: &[flowkvm_protocol::MonitorInfo],
    yours: &[(i32, i32, i32, i32)],
    tx: mpsc::Sender<crate::router::Outgoing>,
) {
    use flowkvm_screen_layout::{Layout, LayoutOptions, MachineScreens, Monitor, Rect};
    let cfg = ctx.cfg.read().clone();
    let own = ctx.platform.monitors();
    if own.len() != yours.len() || host.is_empty() {
        return; // the arrangement is from before a screen change; a new one follows
    }
    let mut layout = Layout::new(
        vec![
            MachineScreens {
                monitors: own.iter().map(Monitor::from).collect(),
                offset: (0, 0),
            },
            MachineScreens {
                monitors: host.iter().map(Monitor::from).collect(),
                offset: (0, 0),
            },
        ],
        LayoutOptions {
            corner_dead_zone: cfg.input.corner_dead_zone_px.max(0),
            adjacency_tolerance: cfg.input.adjacency_tolerance_px.max(0),
            entry_inset: 1,
            cross_gaps: cfg.layout.cross_gaps,
        },
    );
    for (i, r) in yours.iter().enumerate() {
        layout.place_monitor(0, i, Rect::new(r.0, r.1, r.2, r.3));
    }
    let mut cur = ctx.capture.lock();
    if tx.is_closed() {
        return; // that connection ended while this was starting
    }
    if let Some(c) = cur.as_ref() {
        c.sink.send(crate::router::RouterCommand::SetLayout(layout));
        return;
    }
    let state = Arc::new(crate::router::RouterShared::default());
    let router = crate::router::Router::new(
        crate::platform::PlatformRouterIo,
        layout,
        crate::engine::router_options(&cfg),
        state.clone(),
        None,
    );
    match ctx.platform.start_hooks(router) {
        Ok(sink) => {
            sink.send(crate::router::RouterCommand::TargetUp {
                idx: 1,
                generation: sid,
                tx,
            });
            tracing::info!("two-way control: this PC's keyboard and mouse can reach the host");
            let (caps, detail) = ctx.platform.capabilities();
            if caps & flowkvm_protocol::caps::CAPTURE == 0 {
                ctx.hub.emit(EngineEvent::Notice {
                    message: format!(
                        "To use this PC's own keyboard and mouse on the other PC, allow it first. {detail}"
                    ),
                });
            }
            *cur = Some(TwoWay { sink, state });
        }
        Err(e) => tracing::warn!(error = %e, "two-way control: can't capture input here"),
    }
}

/// Stop capturing this PC's own keyboard and mouse (two-way control turned off).
pub fn stop_capture(ctx: &ClientCtx) {
    if ctx.capture.lock().take().is_some() {
        ctx.platform.stop_hooks();
        tracing::info!("two-way control off");
    }
}

fn stop_two_way(ctx: &ClientCtx, sid: u64) {
    if let Some(TwoWay { sink, .. }) = ctx.capture.lock().take() {
        sink.send(crate::router::RouterCommand::TargetDown {
            idx: 1,
            generation: sid,
        });
        ctx.platform.stop_hooks();
    }
}

/// Connection manager. Runs until aborted.
/// How long a host must keep answering "not paired" before this PC drops the pairing (a host
/// that is switching roles or restarting refuses for a moment).
const REFUSAL_GRACE: Duration = if cfg!(test) {
    Duration::from_millis(500)
} else {
    Duration::from_secs(15)
};

pub async fn run_client(ctx: Arc<ClientCtx>) {
    let client_cfg = match flowkvm_security::client_config(&ctx.store.identity) {
        Ok(c) => c,
        Err(e) => {
            ctx.hub.set_state(ConnState::Error, e.to_string());
            return;
        }
    };
    let transport = TcpTlsTransport::new(client_cfg, Duration::from_secs(3));
    let mut backoff = Backoff::default();
    let mut lost_at: Option<Instant> = None;
    // First "not paired" answer from a host: a pairing is only dropped when the host keeps
    // refusing for a while (not during a brief role swap or restart).
    let mut refused_since: Option<([u8; 32], Instant)> = None;
    loop {
        if ctx.paused.load(std::sync::atomic::Ordering::Relaxed) {
            ctx.hub
                .set_state(ConnState::Disconnected, "Disconnected by user");
            ctx.kick.notified().await;
            continue;
        }
        let pairing = ctx.pending_pair.lock().clone();
        let Some(addr) = ctx.choose_target(pairing.as_ref()) else {
            let detail = if ctx.store.peers().iter().any(|p| p.role == Role::Host) {
                "Looking for the paired PC on the network…"
            } else {
                "Not connected to another PC yet."
            };
            ctx.hub.set_state(ConnState::Discovering, detail);
            tokio::select! {
                _ = ctx.kick.notified() => {}
                _ = tokio::time::sleep(Duration::from_secs(1)) => {}
            }
            continue;
        };
        let state = if pairing.is_some() {
            ConnState::Pairing
        } else if lost_at.is_some() {
            ConnState::Reconnecting
        } else {
            ConnState::Connecting
        };
        ctx.hub.set_state(state, format!("Connecting to {addr}"));

        let attempt = async {
            let conn = transport.connect(addr).await.map_err(Attempt::Net)?;
            if let Some(expected) = pairing.as_ref().and_then(|p| p.expect_host) {
                if conn.peer_fingerprint != expected {
                    return Err(Attempt::Net(NetError::Other(
                        "the PC at that address is not the one that invited this PC".into(),
                    )));
                }
            }
            let (r, w) = tokio::io::split(conn.stream);
            let mut r = FrameReader::new(r);
            let mut w = FrameWriter::new(w);
            let hs = client_handshake(
                &mut r,
                &mut w,
                &conn.peer_fingerprint,
                &ctx.store,
                pairing.as_ref().map(|p| p.code.as_str()),
                &ctx.name,
                Duration::from_secs(10),
            )
            .await
            .map_err(|e| Attempt::Handshake(e, conn.peer_fingerprint))?;
            Ok::<_, Attempt>((hs, r, w, conn.local_addr))
        };
        match attempt.await {
            Ok((hs, r, w, local)) => {
                refused_since = None;
                if pairing.is_some() {
                    *ctx.pending_pair.lock() = None;
                }
                if hs.newly_paired {
                    ctx.hub.emit(EngineEvent::Paired {
                        name: hs.peer.name.clone(),
                    });
                }
                if let Some(t) = lost_at.take() {
                    ctx.hub
                        .diag
                        .reconnect_ms
                        .record_us(t.elapsed().as_millis() as u32);
                    ctx.hub.diag.reconnects.inc();
                }
                backoff.reset();
                run_session(&ctx, hs, r, w, addr, local).await;
                lost_at = Some(Instant::now());
                if !ctx.cfg.read().network.auto_reconnect {
                    ctx.hub
                        .set_state(ConnState::Disconnected, "Disconnected (auto-reconnect off)");
                    ctx.kick.notified().await;
                    continue;
                }
                // Reconnect immediately once, then back off.
                continue;
            }
            Err(Attempt::Net(e)) => {
                ctx.hub.diag.handshake_failures.inc();
                let msg = format!("{addr}: {}", diagnose(&e));
                ctx.hub.set_state(
                    if lost_at.is_some() {
                        ConnState::Reconnecting
                    } else {
                        ConnState::Connecting
                    },
                    msg.clone(),
                );
                ctx.hub.conn.write().last_error = Some(msg);
            }
            Err(Attempt::Handshake(HandshakeError::NotPaired, host_fp)) if pairing.is_none() => {
                // The host forgot this PC (or was reinstalled). The refusal came over TLS from
                // the certificate we pinned, so it is genuine: forget it here too instead of
                // retrying forever, and tell the user once.
                ctx.hub.diag.handshake_failures.inc();
                let first = match refused_since {
                    Some((fp, t)) if fp == host_fp => t,
                    _ => {
                        refused_since = Some((host_fp, Instant::now()));
                        Instant::now()
                    }
                };
                if first.elapsed() < REFUSAL_GRACE {
                    tokio::select! {
                        _ = ctx.kick.notified() => {}
                        _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                    }
                    continue;
                }
                refused_since = None;
                let gone = ctx.store.find_by_fingerprint(&host_fp);
                if let Some(p) = &gone {
                    let _ = ctx.store.remove_peer(&p.machine_id);
                    tracing::info!(host = %p.name, "host no longer recognises this PC; pairing removed");
                    ctx.hub.emit(EngineEvent::Notice {
                        message: format!(
                            "{} removed this PC, so the pairing was removed here too. Connect them again from Home.",
                            p.name
                        ),
                    });
                }
                ctx.hub
                    .set_state(ConnState::Discovering, "Not connected to another PC yet.");
                ctx.hub.emit(EngineEvent::Status);
                if gone.is_none() {
                    tokio::select! {
                        _ = ctx.kick.notified() => {}
                        _ = tokio::time::sleep(Duration::from_secs(30)) => {}
                    }
                }
                continue;
            }
            Err(Attempt::Handshake(e, _)) => {
                ctx.hub.diag.handshake_failures.inc();
                match e {
                    HandshakeError::PairingFailed
                    | HandshakeError::PairingNotActive
                    | HandshakeError::NotPaired => {
                        if pairing.is_some() {
                            *ctx.pending_pair.lock() = None;
                        }
                        let msg = match e {
                            HandshakeError::PairingFailed => "Pairing failed: wrong code.".to_string(),
                            HandshakeError::PairingNotActive => {
                                "The other PC is not waiting for a code any more. Start connecting again.".to_string()
                            }
                            _ => "The other PC no longer recognises this one. Connect them again.".to_string(),
                        };
                        ctx.hub.set_state(ConnState::Error, msg.clone());
                        ctx.hub.set_error(msg);
                        // Wait for user action or a different situation; don't hammer the host.
                        tokio::select! {
                            _ = ctx.kick.notified() => {}
                            _ = tokio::time::sleep(Duration::from_secs(10)) => {}
                        }
                        continue;
                    }
                    other => {
                        let msg = format!("{addr}: {other}");
                        ctx.hub.set_state(ConnState::Reconnecting, msg.clone());
                        ctx.hub.conn.write().last_error = Some(msg);
                    }
                }
            }
        }
        let delay = backoff.next_delay();
        tokio::select! {
            _ = ctx.kick.notified() => backoff.reset(),
            _ = tokio::time::sleep(delay) => {}
        }
    }
}

enum Attempt {
    Net(NetError),
    /// With the host's TLS-verified certificate fingerprint.
    Handshake(HandshakeError, [u8; 32]),
}

fn forward(ctx: &ClientCtx, cmd: InjectCmd) -> Result<(), NetError> {
    match ctx.inject.try_send(cmd) {
        Ok(()) => Ok(()),
        Err(TrySendError::Full(_)) => {
            // Injection is stuck (should never happen): end the session, which makes the
            // injector release everything once it catches up.
            ctx.hub.diag.inject_queue_overflows.inc();
            Err(NetError::Other("injector queue overflow".into()))
        }
        Err(TrySendError::Disconnected(_)) => Err(NetError::Other("injector stopped".into())),
    }
}

/// Run one authenticated session until it ends.
pub async fn run_session<R, W>(
    ctx: &Arc<ClientCtx>,
    hs: crate::session::HandshakeOk,
    mut r: FrameReader<R>,
    mut w: FrameWriter<W>,
    peer: SocketAddr,
    local: SocketAddr,
) where
    R: AsyncRead + Unpin + Send,
    W: AsyncWrite + Unpin + Send,
{
    let sid = hs.session_id;
    // Blocking send is acceptable here: Begin must not be lost and the injector drains fast.
    let _ = ctx.inject.send(InjectCmd::Begin(sid));
    let (ctl_tx, mut ctl_rx) = mpsc::channel::<Control>(64);
    *ctx.control.lock() = Some(ctl_tx.clone());
    let live = Arc::new(LiveSession {
        machine_id: hs.peer.machine_id,
        session_id: sid,
        name: hs.peer.name.clone(),
        peer_address: peer.to_string(),
        local_address: local.to_string(),
        since: Instant::now(),
        peer_version: hs.peer_version.clone(),
        rtt: flowkvm_diagnostics::LatencyWindow::new(16),
        client_stats: Mutex::new(Default::default()),
        peer_info: Mutex::new(None),
        device: Mutex::new(None),
        reverse_begun: Default::default(),
    });
    ctx.hub.add_session(live.clone());
    let wlive = live.clone();
    // Pictures and files travel on a second connection, opened only to hosts that know it.
    let transfer_link = peer_supports_transfer(&hs.peer_version)
        .then(|| spawn_transfer_link(ctx, peer, hs.peer.machine_id, hs.peer.name.clone()));
    ctx.hub.set_state(
        ConnState::Connected,
        format!("Connected to {} ({peer})", hs.peer.name),
    );
    tracing::info!(%peer, host = %hs.peer.name, "connected to host");

    let timeout_ms = ctx.cfg.read().network.session_timeout_ms;
    let monitors = ctx.platform.monitors();
    *ctx.hub.local_monitors.write() = monitors.clone();
    let stats = ctx.inject_stats.clone();
    let hub = ctx.hub.clone();
    let mut my_info = crate::host::local_peer_info(&*ctx.platform, false);
    // Understands two-way control; the PC that shares decides whether it is on.
    my_info.caps |= flowkvm_protocol::caps::TWO_WAY;
    // Two-way control: what this PC's own capture sends to the host.
    let (out_tx, mut out_rx) =
        mpsc::channel::<crate::router::Outgoing>(crate::router::SESSION_QUEUE);
    let out_live = live.clone();
    let swap_mode = ctx.cfg.read().input.ctrl_cmd_swap.clone();
    let protocol = hs.protocol;
    // When input last arrived (ms since `t0`), shared by the reader and the writer.
    let t0 = Instant::now();
    let last_input = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let w_last_input = last_input.clone();
    let writer = async move {
        if protocol >= flowkvm_protocol::PROTOCOL_HID {
            w.push(&Message::PeerInfo(my_info));
        }
        w.push(&Message::ScreenTopology(monitors));
        w.flush().await?;
        // While this PC is being used, send a tiny frame every 40 ms. A Wi-Fi radio that has
        // just transmitted stays awake, so input from the host is delivered at once instead
        // of waiting for the next power-save wake-up (often ~100 ms on laptops and Macs).
        let mut awake = tokio::time::interval(Duration::from_millis(40));
        awake.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let c = tokio::select! {
                c = ctl_rx.recv() => match c {
                    Some(c) => c,
                    None => break,
                },
                Some(o) = out_rx.recv() => {
                    count_two_way(&hub, &o.msg);
                    let host_os = out_live.peer_info.lock().as_ref().map(|i| i.os);
                    let swap = crate::host::should_swap_ctrl_cmd(&swap_mode, host_os);
                    if let Some(m) = crate::host::wire_message(&o.msg, protocol, swap) {
                        w.push(&m);
                    }
                    while let Ok(o) = out_rx.try_recv() {
                        count_two_way(&hub, &o.msg);
                        if let Some(m) = crate::host::wire_message(&o.msg, protocol, swap) {
                            w.push(&m);
                        }
                    }
                    w.flush().await?;
                    continue;
                }
                _ = awake.tick() => {
                    let last = w_last_input.load(std::sync::atomic::Ordering::Relaxed);
                    let now = t0.elapsed().as_millis() as u64;
                    if last != 0 && now.saturating_sub(last) < 1500 {
                        w.push(&Message::Heartbeat { t_us: now * 1000 });
                        w.flush().await?;
                    }
                    continue;
                }
            };
            match c {
                Control::Ack(t_us) => {
                    w.push(&Message::HeartbeatAck {
                        t_us,
                        stats: stats.to_client_stats(),
                    });
                }
                Control::Topology(m) => {
                    w.push(&Message::ScreenTopology(m));
                }
                Control::Clipboard(text, html) => {
                    let c = match html {
                        Some(h) if wlive.peer_can(flowkvm_protocol::caps::RICH_TEXT) => {
                            ClipboardUpdate::rich(&text, &h)
                        }
                        _ => ClipboardUpdate::text(text),
                    };
                    w.push(&Message::ClipboardUpdate(c));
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
                    if !wlive.peer_can(flowkvm_protocol::caps::DEVICE_STATUS) {
                        continue;
                    }
                    w.push(&Message::DeviceStatus(d));
                }
                Control::Power(a) => {
                    if !wlive.peer_can(crate::host::power_cap(a)) {
                        continue;
                    }
                    w.push(&Message::Power(a));
                }
                Control::LockScreen => {
                    if !wlive.peer_can(flowkvm_protocol::caps::LOCK_SCREEN) {
                        continue;
                    }
                    w.push(&Message::LockScreen);
                }
                Control::PeerInfo(info) => {
                    if protocol < flowkvm_protocol::PROTOCOL_HID {
                        continue;
                    }
                    w.push(&Message::PeerInfo(info));
                }
                Control::Notify {
                    from,
                    app,
                    title,
                    body,
                } => {
                    if !wlive.peer_can(flowkvm_protocol::caps::NOTIFY) {
                        continue;
                    }
                    w.push(&Message::Notify {
                        from,
                        app,
                        title,
                        body,
                    });
                }
                Control::Setting(name, on) => {
                    if !wlive.peer_can(flowkvm_protocol::caps::SETTINGS_SYNC) {
                        continue;
                    }
                    w.push(&Message::SettingSync { name, on });
                }
                Control::KeepAwake => {
                    if !wlive.peer_can(flowkvm_protocol::caps::KEEP_AWAKE) {
                        continue;
                    }
                    w.push(&Message::KeepAwake);
                }
                // The controlled PC doesn't send controller input, arrangements or where the pointer is.
                Control::Gamepad(_)
                | Control::Arrangement { .. }
                | Control::PointerHere(_)
                | Control::FindPointer => continue,
            }
            hub.diag.frames_sent.inc();
            w.flush().await?;
        }
        Ok(())
    };
    let rctx = ctx.clone();
    let host_id = hs.peer.machine_id;
    let host_name = hs.peer.name.clone();
    let reader = async move {
        // Last absolute pointer position from the host: where the pointer arrives.
        let mut last_abs = (0, 0);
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
            let received = Instant::now();
            rctx.hub.diag.frames_received.inc();
            if f.session_id != sid {
                rctx.hub.diag.stale_frames.inc();
                continue;
            }
            match f.message {
                Message::Heartbeat { t_us } => {
                    forward(
                        &rctx,
                        InjectCmd::Seen {
                            session: sid,
                            seq: f.seq,
                        },
                    )?;
                    let _ = ctl_tx.try_send(Control::Ack(t_us));
                }
                Message::ClipboardUpdate(c) => {
                    forward(
                        &rctx,
                        InjectCmd::Seen {
                            session: sid,
                            seq: f.seq,
                        },
                    )?;
                    rctx.hub.diag.clipboard_received.inc();
                    if rctx.cfg.read().clipboard.enabled {
                        if let Some((text, html)) = c.parts() {
                            rctx.hub.remember_clip(&text, &host_name);
                            rctx.clipboard.apply_remote(&*rctx.platform, text, html);
                        }
                    }
                }
                Message::Disconnect(reason) => {
                    if reason == DisconnectReason::UserRequested {
                        // Disconnected on the host: stay disconnected until asked to reconnect,
                        // instead of reconnecting straight away.
                        rctx.paused
                            .store(true, std::sync::atomic::Ordering::Relaxed);
                        rctx.hub.mark_disconnected(host_id);
                    }
                    if reason == DisconnectReason::Unpaired {
                        let _ = rctx.store.remove_peer(&host_id);
                        rctx.hub.emit(EngineEvent::Notice {
                            message: format!("{host_name} removed this PC. Connect them again from Home to use it."),
                        });
                    }
                    let _ = forward(
                        &rctx,
                        InjectCmd::Seen {
                            session: sid,
                            seq: f.seq,
                        },
                    );
                    return Ok(());
                }
                Message::Error(e) => return Err(NetError::Other(e.message)),
                Message::SwapRoles => {
                    rctx.hub.emit(EngineEvent::SwapRequested {
                        machine_id: flowkvm_security::hex(&host_id),
                    });
                }
                Message::DeviceStatus(d) => {
                    rctx.wake
                        .remember(&flowkvm_security::hex(&host_id), &d.macs);
                    rctx.hub.set_peer_device(sid, d);
                    forward(
                        &rctx,
                        InjectCmd::Seen {
                            session: sid,
                            seq: f.seq,
                        },
                    )?;
                }
                Message::Arrangement { host, yours } => {
                    // The PC that shares turned two-way control on. Starting capture can wait
                    // (a permission prompt on a Mac): never in this loop, which must keep
                    // reading or the connection times out.
                    let (c, tx) = (rctx.clone(), out_tx.clone());
                    std::thread::spawn(move || start_two_way(&c, sid, &host, &yours, tx));
                    forward(
                        &rctx,
                        InjectCmd::Seen {
                            session: sid,
                            seq: f.seq,
                        },
                    )?;
                }
                Message::Gamepad(g) => {
                    rctx.platform.play_gamepad(g);
                    forward(
                        &rctx,
                        InjectCmd::Seen {
                            session: sid,
                            seq: f.seq,
                        },
                    )?;
                }
                Message::SettingSync { name, on } => {
                    rctx.hub.emit(EngineEvent::PeerSetting {
                        name,
                        on,
                        peer: host_name.clone(),
                    });
                    forward(
                        &rctx,
                        InjectCmd::Seen {
                            session: sid,
                            seq: f.seq,
                        },
                    )?;
                }
                Message::FindPointer => {
                    rctx.hub.emit(EngineEvent::FindPointer {
                        x: last_abs.0,
                        y: last_abs.1,
                    });
                    forward(
                        &rctx,
                        InjectCmd::Seen {
                            session: sid,
                            seq: f.seq,
                        },
                    )?;
                }
                Message::PointerHere(here) => {
                    rctx.hub
                        .pointer_here
                        .store(here, std::sync::atomic::Ordering::Relaxed);
                    rctx.hub.emit(EngineEvent::Status);
                    forward(
                        &rctx,
                        InjectCmd::Seen {
                            session: sid,
                            seq: f.seq,
                        },
                    )?;
                }
                Message::KeepAwake => {
                    crate::sync::keep_awake_for_peer(&rctx.hub, &rctx.platform);
                    forward(
                        &rctx,
                        InjectCmd::Seen {
                            session: sid,
                            seq: f.seq,
                        },
                    )?;
                }
                Message::Power(a) => {
                    crate::sync::power_for_peer(
                        &rctx.hub,
                        &rctx.cfg,
                        &rctx.platform,
                        a,
                        &host_name,
                    );
                    forward(
                        &rctx,
                        InjectCmd::Seen {
                            session: sid,
                            seq: f.seq,
                        },
                    )?;
                }
                Message::Notify {
                    from,
                    app,
                    title,
                    body,
                } => {
                    crate::sync::notification_for_peer(
                        &rctx.hub, &rctx.cfg, from, app, title, body,
                    );
                    forward(
                        &rctx,
                        InjectCmd::Seen {
                            session: sid,
                            seq: f.seq,
                        },
                    )?;
                }
                Message::LockScreen => {
                    crate::sync::lock_for_peer(&rctx.hub, &rctx.cfg, &rctx.platform);
                    forward(
                        &rctx,
                        InjectCmd::Seen {
                            session: sid,
                            seq: f.seq,
                        },
                    )?;
                }
                Message::PeerInfo(info) => {
                    if info.caps & flowkvm_protocol::caps::DEVICE_STATUS != 0 {
                        let _ = ctl_tx
                            .try_send(Control::DeviceStatus(rctx.hub.local_device.read().clone()));
                    }
                    rctx.hub.set_peer_info(sid, info);
                    forward(
                        &rctx,
                        InjectCmd::Seen {
                            session: sid,
                            seq: f.seq,
                        },
                    )?;
                }
                msg @ (Message::MouseMove(_)
                | Message::MouseButton(_)
                | Message::MouseWheel(_)
                | Message::MouseWheelV1(_)
                | Message::Key(_)
                | Message::KeyV1(_)
                | Message::ReleaseAll
                | Message::StateSnapshot(_)
                | Message::StateSnapshotV1(_)
                | Message::LockState(_)) => {
                    last_input.store(
                        (t0.elapsed().as_millis() as u64).max(1),
                        std::sync::atomic::Ordering::Relaxed,
                    );
                    // Two-way control: the host's mouse came over, so this PC's own pointer
                    // comes back here if it was on the host.
                    if matches!(
                        msg,
                        Message::MouseMove(_) | Message::MouseButton(_) | Message::Key(_)
                    ) {
                        if let Some(c) = rctx.capture.lock().as_ref() {
                            if c.state.owner.load(std::sync::atomic::Ordering::Relaxed)
                                != flowkvm_state::LOCAL_OWNER
                            {
                                c.sink.send(crate::router::RouterCommand::Yield);
                            }
                        }
                    }
                    match &msg {
                        Message::MouseMove(m) if m.mode == flowkvm_protocol::MoveMode::Absolute => {
                            last_abs = (m.x, m.y);
                        }
                        // Sent by the host each time the pointer comes over to this PC.
                        Message::LockState(_) => {
                            rctx.platform.wake_display();
                            rctx.hub.emit(EngineEvent::PointerArrived {
                                x: last_abs.0,
                                y: last_abs.1,
                            })
                        }
                        _ => {}
                    }
                    forward(
                        &rctx,
                        InjectCmd::Frame {
                            session: sid,
                            seq: f.seq,
                            msg,
                            received,
                        },
                    )?;
                }
                _ => forward(
                    &rctx,
                    InjectCmd::Seen {
                        session: sid,
                        seq: f.seq,
                    },
                )?,
            }
        }
    };
    let result = tokio::select! {
        r = reader => r,
        w = writer => w,
    };
    if let Some(t) = transfer_link {
        t.abort();
    }
    ctx.platform.reset_gamepads();
    stop_two_way(ctx, sid);
    // The injector releases everything for this session. Blocking send: must not be lost.
    let _ = ctx.inject.send(InjectCmd::End(sid));
    *ctx.control.lock() = None;
    ctx.hub.remove_session(sid);
    match result {
        Ok(()) => {
            tracing::info!("host closed the session");
            ctx.hub
                .set_state(ConnState::Reconnecting, "Host closed the connection");
        }
        Err(e) => {
            tracing::info!(error = %e, "session lost");
            let msg = format!("Connection lost: {}", diagnose(&e));
            ctx.hub.set_state(ConnState::Reconnecting, msg.clone());
            ctx.hub.conn.write().last_error = Some(msg);
        }
    }
}

/// Keep a transfer connection to the host while the input session lives (aborted by the
/// caller when the session ends). Reconnects after failures.
fn spawn_transfer_link(
    ctx: &Arc<ClientCtx>,
    addr: SocketAddr,
    host_id: [u8; 16],
    host_name: String,
) -> tokio::task::JoinHandle<()> {
    let ctx = ctx.clone();
    tokio::spawn(async move {
        let Ok(tls) = flowkvm_security::client_config(&ctx.store.identity) else {
            return;
        };
        let transport = TcpTlsTransport::new(tls, Duration::from_secs(5));
        loop {
            match transport.connect(addr).await {
                Ok(conn) => {
                    flowkvm_networking::transport::mark_bulk(conn.stream.get_ref().0);
                    let (r, w) = tokio::io::split(conn.stream);
                    let mut r = FrameReader::new(r);
                    let mut w = FrameWriter::new(w);
                    let hs = client_handshake_for(
                        &mut r,
                        &mut w,
                        &conn.peer_fingerprint,
                        &ctx.store,
                        None,
                        &ctx.name,
                        Duration::from_secs(10),
                        PURPOSE_TRANSFER,
                    )
                    .await;
                    match hs {
                        Ok(hs) if hs.peer.machine_id == host_id => {
                            ctx.transfers
                                .clone()
                                .run_link(host_id, host_name.clone(), &hs.peer_version, r, w)
                                .await;
                        }
                        Ok(_) => return, // a different host answered: give up
                        Err(e) => tracing::debug!(error = %e, "transfer link handshake failed"),
                    }
                }
                Err(e) => tracing::debug!(error = %e, "transfer link connect failed"),
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_address_parsing() {
        assert_eq!(
            parse_host_address("192.168.1.5", 47800),
            Some("192.168.1.5:47800".parse().unwrap())
        );
        assert_eq!(
            parse_host_address(" 10.0.0.2:5000 ", 47800),
            Some("10.0.0.2:5000".parse().unwrap())
        );
        assert_eq!(parse_host_address("", 47800), None);
    }
}
