//! The FlowKVM engine: owns the runtime, the role service and all shared state. The UI talks
//! to it only through [`Engine`] methods and [`EngineEvent`]s; closing the UI never stops it.

use crate::client::{run_client, run_discovery, ClientCtx, PendingPair};
use crate::config::{Config, DisabledEdge, MachinePlacement};
use crate::host::{run_host, HostCtx, LayoutMachineView};
use crate::hotkey::Hotkey;
use crate::injector::{InjectCmd, InjectorThread};
use crate::platform::{Platform, PlatformRouterIo, RouterSink};
use crate::router::{
    Router, RouterCommand, RouterEvent, RouterOptions, RouterShared, SwitchReason,
};
use crate::session::PairingWindow;
use crate::status::{ConnState, DiscoveredView, EngineEvent, PairingView, SessionView, StatusHub};
use crate::store::{PeerView, Store};
use crate::sync::{ClipboardSync, Control};
use flowkvm_diagnostics::{Percentiles, RateMeter};
use flowkvm_input_windows::{HookStats, InputDeviceInfo, MachineInfo, ProcessSample, SysEvent};
use flowkvm_networking::discovery::{list_interfaces, run_announcer, Beacon, InterfaceInfo};
use flowkvm_protocol::{DisconnectReason, MonitorInfo, Role};
use flowkvm_security::{fingerprint_display, hex, normalize_pairing_code};
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc};
use tokio::task::JoinHandle;

pub const PAIRING_TTL: Duration = Duration::from_secs(120);

pub struct EngineOptions {
    pub home: PathBuf,
    pub platform: Arc<dyn Platform>,
}

impl EngineOptions {
    #[cfg(windows)]
    pub fn windows(home: Option<PathBuf>) -> Self {
        Self {
            home: home.unwrap_or_else(crate::config::default_home),
            platform: Arc::new(crate::platform::WindowsPlatform::new()),
        }
    }
}

enum Service {
    Host {
        ctx: Arc<HostCtx>,
        tasks: Vec<JoinHandle<()>>,
    },
    Client {
        ctx: Arc<ClientCtx>,
        tasks: Vec<JoinHandle<()>>,
        injector: InjectorThread,
    },
}

struct Inner {
    rt: tokio::runtime::Handle,
    config_path: PathBuf,
    store: Arc<Store>,
    cfg: Arc<RwLock<Config>>,
    hub: Arc<StatusHub>,
    platform: Arc<dyn Platform>,
    router_shared: Arc<RouterShared>,
    service: Mutex<Option<Service>>,
    started: Instant,
    epoch: Instant,
    machine: MachineInfo,
    cpu: Mutex<(ProcessSample, Instant, f64)>,
    rate: Mutex<RateMeter>,
}

pub struct Engine {
    rt: Option<tokio::runtime::Runtime>,
    inner: Arc<Inner>,
    _log_guard: Option<tracing_appender::non_blocking::WorkerGuard>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatusSnapshot {
    pub app_version: String,
    pub machine_name: String,
    pub machine_id: String,
    pub os: String,
    pub elevated: bool,
    pub fingerprint: String,
    pub role: Role,
    pub state: ConnState,
    pub detail: String,
    pub last_error: Option<String>,
    pub listen_address: String,
    pub sharing_enabled: bool,
    pub control_owner: String,
    pub control_is_local: bool,
    pub peers: Vec<PeerView>,
    pub sessions: Vec<SessionView>,
    pub discovered: Vec<DiscoveredView>,
    pub pairing: Option<PairingView>,
    pub pairing_in_progress: bool,
    pub uptime_secs: u64,
    pub local_monitors: Vec<MonitorInfo>,
    pub interfaces: Vec<InterfaceInfo>,
    pub emergency_hotkey: String,
    pub config_dir: String,
    /// Wi-Fi adapters in low-latency mode right now (empty when off or not on Wi-Fi).
    pub wifi_low_latency: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct InjectPercentiles {
    pub p50_us: u32,
    pub p95_us: u32,
    pub p99_us: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticsSnapshot {
    pub capture_to_send: Percentiles,
    pub route_decision: Percentiles,
    pub network_rtt: Percentiles,
    pub receive_to_inject: InjectPercentiles,
    /// capture→send p50 + RTT p50 / 2 + receive→inject p50. An estimate, not a measurement.
    pub estimated_end_to_end_p50_us: Option<u32>,
    pub estimated_end_to_end_p95_us: Option<u32>,
    pub frames_sent: u64,
    pub frames_received: u64,
    pub bytes_sent: u64,
    pub events_forwarded: u64,
    pub events_per_sec: f64,
    pub dropped_moves: u64,
    pub overflow_aborts: u64,
    pub switches: u64,
    pub emergencies: u64,
    pub stale_frames: u64,
    pub reconnects: u64,
    pub reconnect_ms: Percentiles,
    pub handshake_failures: u64,
    pub session_timeouts: u64,
    pub injected: u64,
    pub rejected_duplicates: u64,
    pub rejected_stale_session: u64,
    pub sequence_gaps: u64,
    pub watchdog_releases: u64,
    pub inject_failures: u64,
    pub held_keys: u16,
    pub held_buttons: u8,
    pub clipboard_sent: u64,
    pub clipboard_received: u64,
    pub hook: Option<HookStats>,
    pub cpu_percent: f64,
    pub working_set_mb: f64,
    pub private_mb: f64,
    pub input_devices: Vec<InputDeviceInfo>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlacementUpdate {
    pub id: String,
    pub x: i32,
    pub y: i32,
}

fn router_options(cfg: &Config) -> RouterOptions {
    RouterOptions {
        sharing_enabled: cfg.input.sharing_enabled,
        switch_cooldown: Duration::from_millis(cfg.input.switch_cooldown_ms),
        lock_while_button_held: cfg.input.lock_while_button_held,
        mouse_mode: cfg.input.mouse_mode,
        hotkey: Hotkey::parse(&cfg.input.emergency_hotkey)
            .unwrap_or_else(|_| Hotkey::parse("Ctrl+Alt+Shift+F12").unwrap()),
    }
}

impl Engine {
    pub fn start(opts: EngineOptions) -> Result<Self, String> {
        std::fs::create_dir_all(&opts.home).map_err(|e| e.to_string())?;
        let config_path = opts.home.join("config.toml");
        let mut cfg = Config::load(&config_path).map_err(|e| format!("config: {e}"))?;
        if cfg.validate().is_err() {
            tracing::warn!("invalid config values; falling back to defaults where needed");
            let def = Config::default();
            cfg.network = def.network.clone();
            if Hotkey::parse(&cfg.input.emergency_hotkey).is_err() {
                cfg.input.emergency_hotkey = def.input.emergency_hotkey;
            }
        }
        let log_guard = crate::logging::init(&opts.home, &cfg.app.log_level);
        if !opts.platform.disable_power_throttling() {
            tracing::debug!("power throttling opt-out not applied");
        }
        let store = Arc::new(Store::open(&opts.home).map_err(|e| e.to_string())?);
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("flowkvm-net")
            .on_thread_start(|| {
                // Network readers forward input to the injector: keep their wake-up latency low.
                #[cfg(windows)]
                flowkvm_input_windows::raise_current_thread_priority();
            })
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let machine = opts.platform.machine_info();
        let inner = Arc::new(Inner {
            rt: rt.handle().clone(),
            config_path,
            store,
            hub: Arc::new(StatusHub::new(cfg.role)),
            cfg: Arc::new(RwLock::new(cfg)),
            platform: opts.platform.clone(),
            router_shared: Arc::new(RouterShared::default()),
            service: Mutex::new(None),
            started: Instant::now(),
            epoch: Instant::now(),
            machine,
            cpu: Mutex::new((ProcessSample::default(), Instant::now(), 0.0)),
            rate: Mutex::new(RateMeter::new(Instant::now())),
        });
        // System events → engine (weak ref: the callback must not keep the engine alive).
        let weak = Arc::downgrade(&inner);
        opts.platform
            .start_system_events(Box::new(move |ev| on_sys_event(&weak, ev)))
            .map_err(|e| format!("system events: {e}"))?;
        let engine = Self {
            rt: Some(rt),
            inner,
            _log_guard: log_guard,
        };
        engine.inner.start_service()?;
        tracing::info!(
            version = crate::session::APP_VERSION,
            machine = %engine.inner.name(),
            "FlowKVM engine started"
        );
        Ok(engine)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<EngineEvent> {
        self.inner.hub.events.subscribe()
    }

    pub fn config(&self) -> Config {
        self.inner.cfg.read().clone()
    }

    /// Validate, persist and apply a new configuration. Restarts only the subsystems that
    /// need it (role or network changes); other changes apply live.
    pub fn update_config(&self, new: Config) -> Result<(), String> {
        new.validate()?;
        let old = self.inner.cfg.read().clone();
        if old == new {
            return Ok(());
        }
        new.save(&self.inner.config_path)
            .map_err(|e| e.to_string())?;
        *self.inner.cfg.write() = new.clone();
        let _ = crate::logging::set_level(&new.app.log_level);
        let restart = old.role != new.role
            || old.network != new.network
            || old.machine_name != new.machine_name;
        if restart {
            self.inner.stop_service();
            *self.inner.hub.role.write() = new.role;
            self.inner.start_service()?;
        } else {
            self.inner.apply_live();
        }
        self.inner.hub.emit(EngineEvent::Status);
        Ok(())
    }

    pub fn set_sharing(&self, enabled: bool) -> Result<(), String> {
        let mut c = self.config();
        c.input.sharing_enabled = enabled;
        self.update_config(c)
    }

    pub fn emergency_release(&self) {
        match &*self.inner.service.lock() {
            Some(Service::Host { ctx, .. }) => ctx.router.send(RouterCommand::EmergencyRelease),
            Some(Service::Client { ctx, .. }) => {
                let _ = ctx.inject.send(InjectCmd::ReleaseNow);
            }
            None => {}
        }
        self.inner.hub.emit(EngineEvent::Notice {
            message: "Emergency release: local control restored, all remote keys released".into(),
        });
    }

    /// Disconnect all sessions. A client stays disconnected until [`Engine::reconnect`].
    pub fn disconnect(&self) {
        match &*self.inner.service.lock() {
            Some(Service::Host { ctx, .. }) => {
                ctx.router.send(RouterCommand::ForceLocal);
                ctx.broadcast(Control::Disconnect(DisconnectReason::UserRequested));
            }
            Some(Service::Client { ctx, .. }) => {
                ctx.paused.store(true, Relaxed);
                ctx.send_control(Control::Disconnect(DisconnectReason::UserRequested));
                ctx.kick.notify_one();
            }
            None => {}
        }
    }

    pub fn reconnect(&self) {
        if let Some(Service::Client { ctx, .. }) = &*self.inner.service.lock() {
            ctx.paused.store(false, Relaxed);
            ctx.kick.notify_one();
        }
    }

    /// Host: open a pairing window and return the code to show.
    pub fn start_pairing(&self) -> Result<PairingView, String> {
        let guard = self.inner.service.lock();
        let Some(Service::Host { ctx, .. }) = &*guard else {
            return Err("pairing codes are generated on the host".into());
        };
        let w = PairingWindow::new(PAIRING_TTL);
        let view = PairingView {
            code: w.display.clone(),
            expires_in_secs: PAIRING_TTL.as_secs(),
        };
        *ctx.pairing.lock() = Some(w);
        self.inner.hub.emit(EngineEvent::Status);
        Ok(view)
    }

    pub fn cancel_pairing(&self) {
        match &*self.inner.service.lock() {
            Some(Service::Host { ctx, .. }) => *ctx.pairing.lock() = None,
            Some(Service::Client { ctx, .. }) => *ctx.pending_pair.lock() = None,
            None => {}
        }
        self.inner.hub.emit(EngineEvent::Status);
    }

    /// Client: pair with a host using the code it displays. `target` is an address
    /// ("192.168.1.10[:port]") or a discovered machine id; empty = automatic.
    pub fn pair_with(&self, code: &str, target: Option<&str>) -> Result<(), String> {
        let code =
            normalize_pairing_code(code).ok_or("the code must be 8 characters (e.g. ABCD-1234)")?;
        let guard = self.inner.service.lock();
        let Some(Service::Client { ctx, .. }) = &*guard else {
            return Err("switch this machine to the client role to pair with a host".into());
        };
        let port = self.inner.cfg.read().network.port;
        let target = match target.map(str::trim).filter(|t| !t.is_empty()) {
            None => None,
            Some(t) => {
                let by_id = flowkvm_security::unhex::<16>(t)
                    .and_then(|id| ctx.discovered.lock().get(&id).map(|d| d.addr));
                Some(
                    by_id
                        .or_else(|| crate::client::parse_host_address(t, port))
                        .ok_or("unknown host address")?,
                )
            }
        };
        *ctx.pending_pair.lock() = Some(PendingPair { code, target });
        ctx.paused.store(false, Relaxed);
        ctx.kick.notify_one();
        Ok(())
    }

    pub fn unpair(&self, machine_id_hex: &str) -> Result<(), String> {
        let id = flowkvm_security::unhex::<16>(machine_id_hex).ok_or("bad machine id")?;
        self.inner
            .store
            .remove_peer(&id)
            .map_err(|e| e.to_string())?;
        match &*self.inner.service.lock() {
            Some(Service::Host { ctx, .. }) => {
                if let Some((_, tx)) = ctx.controls.lock().get(&id) {
                    let _ = tx.try_send(Control::Disconnect(DisconnectReason::Unpaired));
                }
            }
            Some(Service::Client { ctx, .. }) => {
                ctx.send_control(Control::Disconnect(DisconnectReason::Unpaired));
            }
            None => {}
        }
        self.inner.hub.emit(EngineEvent::Status);
        Ok(())
    }

    /// Host: machines for the arrangement editor. Client: just this machine.
    pub fn layout(&self) -> Vec<LayoutMachineView> {
        match &*self.inner.service.lock() {
            Some(Service::Host { ctx, .. }) => ctx.layout_view(),
            _ => vec![LayoutMachineView {
                id: "host".into(),
                name: self.inner.name(),
                is_host: true,
                connected: true,
                x: 0,
                y: 0,
                monitors: self.inner.platform.monitors(),
            }],
        }
    }

    pub fn disabled_edges(&self) -> Vec<DisabledEdge> {
        self.inner.cfg.read().layout.disabled_edges.clone()
    }

    /// Host: save machine placements (world offsets) and disabled edges.
    pub fn save_layout(
        &self,
        placements: Vec<PlacementUpdate>,
        disabled_edges: Vec<DisabledEdge>,
    ) -> Result<(), String> {
        let mut cfg = self.config();
        for p in placements {
            if p.id == "host" {
                continue;
            }
            match cfg
                .layout
                .machines
                .iter_mut()
                .find(|m| m.machine_id == p.id)
            {
                Some(m) => {
                    m.x = p.x;
                    m.y = p.y;
                }
                None => cfg.layout.machines.push(MachinePlacement {
                    machine_id: p.id,
                    x: p.x,
                    y: p.y,
                    monitors: Vec::new(),
                }),
            }
        }
        cfg.layout.disabled_edges = disabled_edges;
        cfg.save(&self.inner.config_path)
            .map_err(|e| e.to_string())?;
        *self.inner.cfg.write() = cfg;
        self.inner.apply_live();
        Ok(())
    }

    pub fn status(&self) -> StatusSnapshot {
        let i = &self.inner;
        let cfg = i.cfg.read().clone();
        let conn = i.hub.conn.read();
        let owner_idx = i.router_shared.owner.load(Relaxed);
        let (control_owner, pairing, discovered, pairing_in_progress) = match &*i.service.lock() {
            Some(Service::Host { ctx, .. }) => {
                let p = ctx
                    .pairing
                    .lock()
                    .clone()
                    .filter(|w| w.is_valid())
                    .map(|w| PairingView {
                        code: w.display,
                        expires_in_secs: w
                            .expires
                            .saturating_duration_since(Instant::now())
                            .as_secs(),
                    });
                (
                    ctx.machines.lock().name_of(owner_idx, &i.name()),
                    p,
                    Vec::new(),
                    false,
                )
            }
            Some(Service::Client { ctx, .. }) => {
                let owner = if i.hub.session_count() > 0 {
                    "Host".to_string()
                } else {
                    i.name()
                };
                (
                    owner,
                    None,
                    ctx.discovered_views(),
                    ctx.pending_pair.lock().is_some(),
                )
            }
            None => (i.name(), None, Vec::new(), false),
        };
        StatusSnapshot {
            app_version: crate::session::APP_VERSION.into(),
            machine_name: i.name(),
            machine_id: hex(&i.store.machine_id),
            os: i.machine.os.clone(),
            elevated: i.machine.elevated,
            fingerprint: fingerprint_display(&i.store.identity.fingerprint),
            role: cfg.role,
            state: conn.state,
            detail: conn.detail.clone(),
            last_error: conn.last_error.clone(),
            listen_address: conn.listen_address.clone(),
            sharing_enabled: cfg.input.sharing_enabled,
            control_is_local: cfg.role == Role::Client || owner_idx == 0,
            control_owner,
            peers: i.store.peer_views(),
            sessions: i.hub.sessions.read().iter().map(|s| s.view()).collect(),
            discovered,
            pairing,
            pairing_in_progress,
            uptime_secs: i.started.elapsed().as_secs(),
            local_monitors: i.hub.local_monitors.read().clone(),
            interfaces: list_interfaces(),
            emergency_hotkey: cfg.input.emergency_hotkey.clone(),
            config_dir: i.store.dir().display().to_string(),
            wifi_low_latency: i.hub.wifi_low_latency.read().clone(),
        }
    }

    pub fn diagnostics(&self) -> DiagnosticsSnapshot {
        let i = &self.inner;
        let d = &i.hub.diag;
        let rs = &i.router_shared;
        let sessions = i.hub.sessions.read().clone();
        let network_rtt = sessions
            .first()
            .map(|s| s.rtt.percentiles())
            .unwrap_or_default();
        let (receive_to_inject, inj) = match &*i.service.lock() {
            Some(Service::Client { injector, .. }) => {
                let p = injector.stats.latency.percentiles();
                let s = &injector.stats;
                (
                    InjectPercentiles {
                        p50_us: p.p50_us,
                        p95_us: p.p95_us,
                        p99_us: p.p99_us,
                    },
                    Some((
                        s.injected.get(),
                        s.rejected_dup.get(),
                        s.rejected_session.get(),
                        s.seq_gaps.get(),
                        s.watchdog_releases.get(),
                        s.inject_failures.get(),
                        s.held_keys.load(Relaxed),
                        s.held_buttons.load(Relaxed),
                    )),
                )
            }
            _ => {
                let cs = sessions
                    .first()
                    .map(|s| *s.client_stats.lock())
                    .unwrap_or_default();
                (
                    InjectPercentiles {
                        p50_us: cs.inject_p50_us,
                        p95_us: cs.inject_p95_us,
                        p99_us: cs.inject_p99_us,
                    },
                    sessions.first().map(|_| {
                        (
                            cs.injected,
                            cs.rejected_dup,
                            cs.rejected_session,
                            0,
                            0,
                            0,
                            cs.held_keys,
                            cs.held_buttons,
                        )
                    }),
                )
            }
        };
        let (injected, dup, stale_s, gaps, wd, fails, hk, hb) = inj.unwrap_or_default();
        let c2s = d.capture_to_send.percentiles();
        let est = |a: u32, rtt: u32, b: u32| -> Option<u32> {
            (network_rtt.samples > 0 && c2s.samples > 0).then_some(a + rtt / 2 + b)
        };
        let forwarded = rs.forwarded.get();
        let events_per_sec = i.rate.lock().sample(
            if *i.hub.role.read() == Role::Host {
                forwarded
            } else {
                injected
            },
            Instant::now(),
        );
        let ps = i.platform.process_sample();
        let cpu_percent = {
            let mut c = i.cpu.lock();
            let dt = c.1.elapsed().as_secs_f64();
            if dt >= 0.5 && c.0.cpu_time_us > 0 {
                let used = ps.cpu_time_us.saturating_sub(c.0.cpu_time_us) as f64 / 1e6;
                c.2 = 100.0 * used / dt / ps.logical_cpus.max(1) as f64;
            }
            if dt >= 0.5 || c.0.cpu_time_us == 0 {
                *c = (ps, Instant::now(), c.2);
            }
            c.2
        };
        DiagnosticsSnapshot {
            capture_to_send: c2s,
            route_decision: rs.route_latency.percentiles(),
            network_rtt,
            receive_to_inject,
            estimated_end_to_end_p50_us: est(
                c2s.p50_us,
                network_rtt.p50_us,
                receive_to_inject.p50_us,
            ),
            estimated_end_to_end_p95_us: est(
                c2s.p95_us,
                network_rtt.p95_us,
                receive_to_inject.p95_us,
            ),
            frames_sent: d.frames_sent.get(),
            frames_received: d.frames_received.get(),
            bytes_sent: d.bytes_sent.get(),
            events_forwarded: forwarded,
            events_per_sec,
            dropped_moves: rs.dropped_moves.get(),
            overflow_aborts: rs.overflow_aborts.get(),
            switches: rs.switches.get(),
            emergencies: rs.emergencies.get(),
            stale_frames: d.stale_frames.get(),
            reconnects: d.reconnects.get(),
            reconnect_ms: d.reconnect_ms.percentiles(),
            handshake_failures: d.handshake_failures.get(),
            session_timeouts: d.session_timeouts.get(),
            injected,
            rejected_duplicates: dup,
            rejected_stale_session: stale_s,
            sequence_gaps: gaps,
            watchdog_releases: wd,
            inject_failures: fails,
            held_keys: hk,
            held_buttons: hb,
            clipboard_sent: d.clipboard_sent.get(),
            clipboard_received: d.clipboard_received.get(),
            hook: i.platform.hook_stats(),
            cpu_percent,
            working_set_mb: ps.working_set_bytes as f64 / 1_048_576.0,
            private_mb: ps.private_bytes as f64 / 1_048_576.0,
            input_devices: i.platform.input_devices(),
        }
    }

    /// Stop the role service and hooks, releasing all input. Idempotent; safe to call from
    /// an exit handler while other references to the engine still exist.
    pub fn stop(&self) {
        self.inner.stop_service();
        self.inner.platform.stop_hooks();
    }

    /// Stop everything, releasing all input. Called on application exit.
    pub fn shutdown(mut self) {
        self.inner.stop_service();
        self.inner.platform.stop_hooks();
        if let Some(rt) = self.rt.take() {
            rt.shutdown_timeout(Duration::from_millis(500));
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.inner.stop_service();
        self.inner.platform.stop_hooks();
        if let Some(rt) = self.rt.take() {
            rt.shutdown_background();
        }
    }
}

impl Inner {
    fn name(&self) -> String {
        let n = self.cfg.read().machine_name.trim().to_string();
        if n.is_empty() {
            self.machine.name.clone()
        } else {
            n
        }
    }

    fn start_service(self: &Arc<Self>) -> Result<(), String> {
        let cfg = self.cfg.read().clone();
        let _enter = self.rt.enter();
        let svc = match cfg.role {
            Role::Host => self.start_host(&cfg)?,
            Role::Client => self.start_client(&cfg)?,
        };
        *self.service.lock() = Some(svc);
        Ok(())
    }

    fn start_host(self: &Arc<Self>, cfg: &Config) -> Result<Service, String> {
        let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<RouterEvent>();
        let router = Router::new(
            PlatformRouterIo,
            flowkvm_screen_layout::Layout::default(),
            router_options(cfg),
            self.router_shared.clone(),
            Some(ev_tx),
        );
        let sink: Arc<dyn RouterSink> = self.platform.start_hooks(router)?;
        let ctx = Arc::new(HostCtx {
            store: self.store.clone(),
            cfg: self.cfg.clone(),
            config_path: self.config_path.clone(),
            hub: self.hub.clone(),
            router: sink,
            platform: self.platform.clone(),
            pairing: Mutex::new(None),
            machines: Mutex::new(Default::default()),
            controls: Mutex::new(Default::default()),
            clipboard: ClipboardSync::default(),
            epoch: self.epoch,
            name: self.name(),
        });
        ctx.set_host_monitors(self.platform.monitors());
        let bind_ip: Ipv4Addr = cfg
            .network
            .bind_address
            .parse()
            .unwrap_or(Ipv4Addr::UNSPECIFIED);
        let mut tasks = Vec::new();
        let c = ctx.clone();
        let bind = SocketAddr::new(bind_ip.into(), cfg.network.port);
        tasks.push(self.rt.spawn(async move {
            let _ = run_host(c, bind).await;
        }));
        if cfg.network.discovery {
            let beacon = Beacon {
                machine_id: self.store.machine_id,
                tcp_port: cfg.network.port,
                fingerprint: self.store.identity.fingerprint,
                name: self.name(),
            };
            let only = (!bind_ip.is_unspecified()).then_some(bind_ip);
            let port = cfg.network.discovery_port;
            tasks.push(self.rt.spawn(async move {
                if let Err(e) = run_announcer(port, beacon, Duration::from_secs(1), only).await {
                    tracing::warn!(error = %e, "discovery announcer stopped");
                }
            }));
        }
        let c = ctx.clone();
        let hub = self.hub.clone();
        tasks.push(self.rt.spawn(async move {
            while let Some(RouterEvent::Switched { to, reason, .. }) = ev_rx.recv().await {
                let owner = c.machines.lock().name_of(to, &c.name);
                tracing::info!(%owner, ?reason, "control switched");
                hub.emit(EngineEvent::ControlChanged {
                    owner,
                    reason: format!("{reason:?}"),
                });
                if matches!(
                    reason,
                    SwitchReason::QueueOverflow | SwitchReason::TargetLost
                ) {
                    hub.emit(EngineEvent::Notice {
                        message: format!("Control returned to this PC ({reason:?})"),
                    });
                }
            }
        }));
        tasks.push(self.spawn_wifi_keeper());
        Ok(Service::Host { ctx, tasks })
    }

    fn start_client(self: &Arc<Self>, cfg: &Config) -> Result<Service, String> {
        let injector = InjectorThread::spawn(
            self.platform.input_sink(),
            Duration::from_millis(cfg.network.watchdog_ms),
        )
        .map_err(|e| e.to_string())?;
        let ctx = Arc::new(ClientCtx {
            store: self.store.clone(),
            cfg: self.cfg.clone(),
            hub: self.hub.clone(),
            platform: self.platform.clone(),
            inject: injector.sender(),
            inject_stats: injector.stats.clone(),
            discovered: Mutex::new(Default::default()),
            kick: tokio::sync::Notify::new(),
            pending_pair: Mutex::new(None),
            control: Mutex::new(None),
            clipboard: ClipboardSync::default(),
            epoch: self.epoch,
            name: self.name(),
            paused: std::sync::atomic::AtomicBool::new(false),
        });
        *self.hub.local_monitors.write() = self.platform.monitors();
        let mut tasks = Vec::new();
        let c = ctx.clone();
        tasks.push(self.rt.spawn(run_client(c)));
        if cfg.network.discovery {
            let c = ctx.clone();
            let port = cfg.network.discovery_port;
            tasks.push(self.rt.spawn(run_discovery(c, port)));
        }
        tasks.push(self.spawn_wifi_keeper());
        Ok(Service::Client {
            ctx,
            tasks,
            injector,
        })
    }

    /// Keep Wi-Fi low-latency mode on exactly while at least one session is connected.
    /// Re-applies every few seconds because Windows only accepts it on a connected adapter
    /// (it is lost when Wi-Fi reconnects).
    fn spawn_wifi_keeper(self: &Arc<Self>) -> JoinHandle<()> {
        let inner = Arc::downgrade(self);
        self.rt.spawn(async move {
            let mut guard: Option<crate::platform::LowLatencyGuard> = None;
            let mut tick = tokio::time::interval(Duration::from_secs(3));
            loop {
                tick.tick().await;
                let Some(i) = inner.upgrade() else { break };
                let want = i.cfg.read().network.wifi_low_latency && i.hub.session_count() > 0;
                if want {
                    // Refresh: covers adapters that reconnected since the last apply. The old
                    // guard is released first (it switches the mode off), then re-enabled, so
                    // the gap is a few microseconds and no WLAN handle accumulates.
                    let platform = i.platform.clone();
                    let old = guard.take();
                    guard = tokio::task::spawn_blocking(move || {
                        drop(old);
                        platform.wifi_low_latency()
                    })
                    .await
                    .ok()
                    .flatten();
                    let names = guard
                        .as_ref()
                        .map(|g| g.adapters.clone())
                        .unwrap_or_default();
                    let mut cur = i.hub.wifi_low_latency.write();
                    if *cur != names {
                        if names.is_empty() {
                            tracing::debug!("no connected Wi-Fi adapter to tune");
                        } else {
                            tracing::info!(adapters = ?names, "Wi-Fi low-latency mode on");
                        }
                        *cur = names;
                    }
                } else if guard.take().is_some() {
                    tracing::info!("Wi-Fi low-latency mode off");
                    i.hub.wifi_low_latency.write().clear();
                }
            }
        })
    }

    fn stop_service(&self) {
        let svc = self.service.lock().take();
        match svc {
            Some(Service::Host { ctx, tasks }) => {
                ctx.router.send(RouterCommand::EmergencyRelease);
                ctx.broadcast(Control::Disconnect(DisconnectReason::Shutdown));
                // Give writers a moment to flush RELEASE_ALL + DISCONNECT.
                std::thread::sleep(Duration::from_millis(50));
                for t in tasks {
                    t.abort();
                }
                self.platform.stop_hooks();
            }
            Some(Service::Client {
                ctx,
                tasks,
                injector,
            }) => {
                ctx.send_control(Control::Disconnect(DisconnectReason::Shutdown));
                std::thread::sleep(Duration::from_millis(30));
                for t in tasks {
                    t.abort();
                }
                drop(injector); // releases everything injected
            }
            None => {}
        }
        self.hub.sessions.write().clear();
        self.hub.set_state(ConnState::Disconnected, "Stopped");
        self.router_shared.owner.store(0, Relaxed);
    }

    fn apply_live(&self) {
        let cfg = self.cfg.read().clone();
        if let Some(Service::Host { ctx, .. }) = &*self.service.lock() {
            ctx.router
                .send(RouterCommand::SetOptions(router_options(&cfg)));
            ctx.rebuild_layout();
        }
        self.router_shared
            .sharing
            .store(cfg.input.sharing_enabled, Relaxed);
    }
}

fn on_sys_event(weak: &Weak<Inner>, ev: SysEvent) {
    let Some(inner) = weak.upgrade() else { return };
    let rt = inner.rt.clone();
    rt.spawn(async move {
        if ev == SysEvent::ClipboardChanged {
            schedule_clipboard(inner).await;
            return;
        }
        let svc = inner.service.lock();
        match (&*svc, ev) {
            (Some(Service::Host { ctx, .. }), SysEvent::DisplayChanged) => {
                tracing::info!("display topology changed");
                ctx.set_host_monitors(inner.platform.monitors());
            }
            (Some(Service::Host { ctx, .. }), SysEvent::SessionLocked | SysEvent::Suspending) => {
                ctx.router.send(RouterCommand::ForceLocal);
            }
            (Some(Service::Client { ctx, .. }), SysEvent::DisplayChanged) => {
                let m = inner.platform.monitors();
                *inner.hub.local_monitors.write() = m.clone();
                let _ = ctx.inject.try_send(InjectCmd::RefreshDesktop);
                ctx.send_control(Control::Topology(m));
            }
            (Some(Service::Client { ctx, .. }), SysEvent::Resumed) => {
                tracing::info!("resumed from sleep; reconnecting");
                ctx.kick.notify_one();
            }
            _ => {}
        }
    });
}

async fn schedule_clipboard(inner: Arc<Inner>) {
    let (enabled, debounce, max) = {
        let c = inner.cfg.read();
        (
            c.clipboard.enabled,
            c.clipboard.debounce_ms,
            c.clipboard.max_bytes,
        )
    };
    if !enabled {
        return;
    }
    let sync_gen = {
        let svc = inner.service.lock();
        match &*svc {
            Some(Service::Host { ctx, .. }) => {
                ctx.clipboard.debounce_generation.fetch_add(1, Relaxed) + 1
            }
            Some(Service::Client { ctx, .. }) => {
                ctx.clipboard.debounce_generation.fetch_add(1, Relaxed) + 1
            }
            None => return,
        }
    };
    tokio::time::sleep(Duration::from_millis(debounce)).await;
    let platform = inner.platform.clone();
    let i2 = inner.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let svc = i2.service.lock();
        match &*svc {
            Some(Service::Host { ctx, .. }) => {
                if ctx.clipboard.debounce_generation.load(Relaxed) != sync_gen {
                    return;
                }
                if let Some(t) = ctx.clipboard.local_changed(&*platform, max) {
                    crate::host::on_local_clipboard(ctx, t);
                }
            }
            Some(Service::Client { ctx, .. }) => {
                if ctx.clipboard.debounce_generation.load(Relaxed) != sync_gen {
                    return;
                }
                if let Some(t) = ctx.clipboard.local_changed(&*platform, max) {
                    ctx.send_control(Control::Clipboard(t));
                }
            }
            None => {}
        }
    })
    .await;
}
