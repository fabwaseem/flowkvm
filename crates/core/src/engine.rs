//! The FlowKVM engine: owns the runtime, the role service and all shared state. The UI talks
//! to it only through [`Engine`] methods and [`EngineEvent`]s; closing the UI never stops it.

use crate::client::{run_client, ClientCtx, PendingPair};
use crate::config::{Config, DisabledEdge, MachinePlacement, ScreenPlacement};
use crate::host::{run_host, HostCtx, LayoutMachineView};
use crate::hotkey::Hotkey;
use crate::injector::{InjectCmd, InjectorThread};
use crate::nearby::{
    bind_listener, incoming_invites, nearby_views, new_nonce, record_beacon, DiscoveredMap,
    InviteState, InviteView, NearbyView, Outgoing, OutgoingView, INVITE_TTL,
};
use crate::platform::{Platform, PlatformRouterIo, RouterSink};
use crate::router::{
    Router, RouterCommand, RouterEvent, RouterOptions, RouterShared, SwitchReason,
};
use crate::session::PairingWindow;
use crate::status::{ConnState, EngineEvent, PairingView, SessionView, StatusHub};
use crate::store::{PeerView, Store};
use crate::sync::{ClipboardSync, Control};
use flowkvm_diagnostics::{Percentiles, RateMeter};
use flowkvm_input_windows::{HookStats, InputDeviceInfo, MachineInfo, ProcessSample, SysEvent};
use flowkvm_networking::discovery::{
    list_interfaces, run_announcer, Beacon, BeaconRole, DeviceKind, InterfaceInfo, Invite,
    InviteKind,
};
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
/// How often the fleet keeper looks (and so at most one fleet pairing attempt per tick).
const FLEET_TICK: Duration = Duration::from_secs(5);

pub struct EngineOptions {
    pub home: PathBuf,
    pub platform: Arc<dyn Platform>,
}

impl EngineOptions {
    /// This OS's real platform (hooks, injection, displays, clipboard).
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    pub fn native(home: Option<PathBuf>) -> Self {
        Self {
            home: home.unwrap_or_else(crate::config::default_home),
            platform: Arc::new(crate::platform::NativePlatform::new()),
        }
    }

    /// Same as [`EngineOptions::native`] (name kept for existing callers).
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    pub fn windows(home: Option<PathBuf>) -> Self {
        Self::native(home)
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
    /// Every machine seen on the LAN (shared with the client connection manager).
    discovered: DiscoveredMap,
    invites: Mutex<InviteState>,
    /// What this machine announces; the announcer re-reads it on every change.
    beacon: tokio::sync::watch::Sender<Beacon>,
    /// Discovery listener + announcer + beacon keeper (independent of the role service).
    discovery_tasks: Mutex<Vec<JoinHandle<()>>>,
    /// Pictures and files on the shared clipboard (lives across role switches).
    transfers: Arc<crate::transfer::Transfers>,
    /// Network adapters of paired PCs, for Wake-on-LAN.
    wake: Arc<crate::wake::WakeBook>,
    /// Settings an administrator manages (policy.toml).
    policy: crate::config::Policy,
    /// Captures this PC's sound for the PC that controls it (sound follows the pointer).
    audio_capture: Mutex<Option<Box<dyn Send>>>,
    /// Injects phone remote input on this PC (created when first used).
    local_sink: Mutex<Option<Box<dyn crate::injector::InputSink>>>,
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
    /// The pointer is on this PC right now (always true when no other PC is connected).
    pub pointer_here: bool,
    pub peers: Vec<PeerView>,
    pub sessions: Vec<SessionView>,
    /// This PC is a laptop (has a battery).
    pub device: DeviceKind,
    /// Other FlowKVM machines on the network.
    pub nearby: Vec<NearbyView>,
    /// Connection invites addressed to this PC, waiting for an answer.
    pub invites: Vec<InviteView>,
    /// The invite this PC is announcing (while connecting to another PC).
    pub outgoing: Option<OutgoingView>,
    pub pairing: Option<PairingView>,
    pub pairing_in_progress: bool,
    pub uptime_secs: u64,
    pub local_monitors: Vec<MonitorInfo>,
    pub interfaces: Vec<InterfaceInfo>,
    pub emergency_hotkey: String,
    pub config_dir: String,
    /// Wi-Fi adapters in low-latency mode right now (empty when off or not on Wi-Fi).
    pub wifi_low_latency: Vec<String>,
    /// Recent picture/file transfers (newest first).
    pub transfers: Vec<crate::transfer::TransferView>,
    /// PCs that can exchange pictures and files with this one right now.
    pub transfer_links: usize,
    /// Where pictures and files received from other PCs are kept.
    pub received_dir: String,
    /// Paired PCs (hex ids) whose connection was ended on purpose and that are not
    /// connected again yet.
    pub disconnected_peers: Vec<String>,
    /// "Stay on this PC" is on: edges don't switch PCs.
    pub stay: bool,
    /// "Type on all PCs" is on.
    pub broadcast: bool,
    /// Microphone sharing: the microphone apps here choose (None: no virtual cable installed).
    pub virtual_mic: Option<String>,
    /// Camera sharing: the camera apps here choose (None: no virtual camera installed).
    pub virtual_cam: Option<String>,
    /// A full-screen app keeps the pointer on this PC right now.
    pub auto_stay: bool,
    /// PCs in PC-switch hotkey order (1, 2, ...): hex ids, "" for this PC. Host only.
    pub switch_order: Vec<String>,
    /// Paired PCs that can be woken from sleep (hex ids).
    pub wakeable: Vec<String>,
    /// Settings an administrator manages ("clipboard.files", …): shown locked.
    pub managed: Vec<String>,
    /// This PC's battery and Wi-Fi signal.
    pub local_device: flowkvm_protocol::DeviceStatus,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct InjectPercentiles {
    pub p50_us: u32,
    pub p95_us: u32,
    pub p99_us: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiagnosticsSnapshot {
    /// How this PC captures and injects input.
    pub backend: String,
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
    pub two_way_keys_sent: u64,
    pub two_way_mouse_sent: u64,
    pub two_way_keys_played: u64,
    pub two_way_mouse_played: u64,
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
    /// World position of each screen, when they were arranged one by one.
    #[serde(default)]
    pub screens: Vec<ScreenPlacement>,
}

pub(crate) fn router_options(cfg: &Config) -> RouterOptions {
    RouterOptions {
        sharing_enabled: cfg.input.sharing_enabled,
        switch_cooldown: Duration::from_millis(cfg.input.switch_cooldown_ms),
        lock_while_button_held: cfg.input.lock_while_button_held,
        mouse_mode: cfg.input.mouse_mode,
        hotkey: Hotkey::parse(&cfg.input.emergency_hotkey)
            .unwrap_or_else(|_| Hotkey::parse("Ctrl+Alt+Shift+F12").unwrap()),
        jump_modifiers: crate::hotkey::parse_modifiers(&cfg.input.switch_modifiers).ok(),
        stay_hotkey: Hotkey::parse(&cfg.input.stay_hotkey).ok(),
        broadcast_hotkey: Hotkey::parse(&cfg.input.broadcast_hotkey).ok(),
        find_pointer: cfg.input.find_pointer,
        hot_corners: [
            &cfg.input.hot_corners.top_left,
            &cfg.input.hot_corners.top_right,
            &cfg.input.hot_corners.bottom_left,
            &cfg.input.hot_corners.bottom_right,
        ]
        .map(|s| crate::router::CornerAction::parse(s)),
        edge_hint: cfg.input.edge_hint,
    }
}

impl Engine {
    pub fn start(opts: EngineOptions) -> Result<Self, String> {
        std::fs::create_dir_all(&opts.home)
            .map_err(|e| format!("can't create {}: {e}", opts.home.display()))?;
        let config_path = opts.home.join("config.toml");
        let policy = crate::config::Policy::load();
        let mut cfg =
            policy.apply(&Config::load(&config_path).map_err(|e| format!("config: {e}"))?);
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
                #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
                crate::platform::backend::raise_current_thread_priority();
            })
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let machine = opts.platform.machine_info();
        let beacon = Beacon {
            machine_id: store.machine_id,
            tcp_port: cfg.network.port,
            fingerprint: store.identity.fingerprint,
            name: machine.name.clone(),
            role: BeaconRole::Host,
            device: DeviceKind::Desktop,
            sessions: 0,
            invite: None,
            version: flowkvm_networking::discovery::BEACON_V2,
        };
        let hub = Arc::new(StatusHub::new(cfg.role));
        let cfg = Arc::new(RwLock::new(cfg));
        let transfers =
            crate::transfer::Transfers::new(opts.platform.clone(), hub.clone(), cfg.clone());
        let inner = Arc::new(Inner {
            wake: Arc::new(crate::wake::WakeBook::open(&opts.home)),
            local_sink: Mutex::new(None),
            audio_capture: Mutex::new(None),
            policy,
            transfers,
            discovered: Default::default(),
            invites: Default::default(),
            beacon: tokio::sync::watch::channel(beacon).0,
            discovery_tasks: Mutex::new(Vec::new()),
            rt: rt.handle().clone(),
            config_path,
            store,
            hub,
            cfg,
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
        engine.inner.start_discovery();
        engine.inner.spawn_pairing_watcher();
        engine.inner.spawn_device_status();
        engine.inner.spawn_profiles_and_power();
        engine.inner.spawn_keep_awake();
        engine.inner.spawn_screens_off();
        engine.inner.watch_notifications();
        engine.inner.spawn_transfer_pacing();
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
        self.inner.update_config(new)
    }

    /// Start connecting this PC with another FlowKVM PC found on the network. The other PC
    /// gets a prompt with Accept / Decline; nothing has to be typed.
    ///
    /// `share_from_here = true`: this PC's keyboard and mouse control the other PC. This PC
    /// becomes the host (switching roles if needed) and accepts pairing only from the other
    /// PC's certificate. `share_from_here = false`: ask the other PC to share its keyboard and
    /// mouse with this one; when it allows, its offer is accepted automatically.
    pub fn connect_device(
        &self,
        machine_id_hex: &str,
        share_from_here: bool,
    ) -> Result<(), String> {
        self.inner.check_new_pairing(machine_id_hex)?;
        let id = flowkvm_security::unhex::<16>(machine_id_hex).ok_or("unknown device")?;
        let peer_fp = self
            .inner
            .discovered
            .lock()
            .get(&id)
            .filter(|d| d.online())
            .map(|d| d.beacon.fingerprint)
            .ok_or("that PC is no longer on the network")?;
        let nonce = new_nonce();
        if share_from_here {
            self.inner.ensure_role(Role::Host)?;
            let code = flowkvm_security::derive_pairing_code(
                nonce,
                &self.inner.store.identity.fingerprint,
                &peer_fp,
            );
            self.open_pairing_window(PairingWindow::for_invite(&code, PAIRING_TTL, peer_fp))?;
        }
        self.inner.invites.lock().outgoing = Some(Outgoing {
            target: id,
            kind: if share_from_here {
                InviteKind::Offer
            } else {
                InviteKind::Request
            },
            nonce,
            expires: Instant::now()
                + if share_from_here {
                    PAIRING_TTL
                } else {
                    INVITE_TTL
                },
        });
        self.inner.refresh_beacon();
        self.inner.hub.emit(EngineEvent::Status);
        Ok(())
    }

    /// Stop announcing an invite and close the pairing window / pending pairing.
    pub fn cancel_connect(&self) {
        self.inner.invites.lock().outgoing = None;
        self.cancel_pairing();
        self.inner.refresh_beacon();
    }

    /// Accept an invite from another PC.
    ///
    /// `Offer` (the other PC shares its keyboard and mouse): this PC becomes its client.
    /// `Request` (the other PC wants this one's keyboard and mouse): this PC becomes the host
    /// and offers back; the requesting PC accepts that offer automatically.
    pub fn accept_invite(&self, machine_id_hex: &str) -> Result<(), String> {
        self.inner.check_new_pairing(machine_id_hex)?;
        let id = flowkvm_security::unhex::<16>(machine_id_hex).ok_or("unknown device")?;
        let (invite, host_fp, online) = {
            let d = self.inner.discovered.lock();
            let e = d.get(&id).ok_or("that PC is no longer on the network")?;
            (e.beacon.invite, e.beacon.fingerprint, e.online())
        };
        let invite = invite
            .filter(|i| i.target == self.inner.store.machine_id)
            .ok_or("that PC is no longer asking to connect")?;
        if !online {
            return Err("that PC is no longer on the network".into());
        }
        match invite.kind {
            InviteKind::Offer => {
                let code = flowkvm_security::derive_pairing_code(
                    invite.nonce,
                    &host_fp,
                    &self.inner.store.identity.fingerprint,
                );
                self.inner.ensure_role(Role::Client)?;
                self.start_pair(&code, Some(machine_id_hex), Some(host_fp))?;
                self.inner.mark_handled(id, invite.nonce);
                self.inner.invites.lock().outgoing = None;
                self.inner.refresh_beacon();
                self.inner.hub.emit(EngineEvent::Status);
                Ok(())
            }
            InviteKind::Request => {
                self.inner.mark_handled(id, invite.nonce);
                self.connect_device(machine_id_hex, true)
            }
            InviteKind::Decline => Err("that PC declined".into()),
        }
    }

    /// Decline an invite. The other PC is told (its dialog shows that this PC declined).
    pub fn decline_invite(&self, machine_id_hex: &str) {
        let Some(id) = flowkvm_security::unhex::<16>(machine_id_hex) else {
            return;
        };
        let nonce = self
            .inner
            .discovered
            .lock()
            .get(&id)
            .and_then(|d| d.beacon.invite)
            .filter(|i| i.kind != InviteKind::Decline)
            .map(|i| i.nonce);
        if let Some(n) = nonce {
            self.inner.mark_handled(id, n);
            // Answer for a few seconds, long enough for the other PC to hear it.
            self.inner.invites.lock().outgoing = Some(Outgoing {
                target: id,
                kind: InviteKind::Decline,
                nonce: n,
                expires: Instant::now() + Duration::from_secs(8),
            });
            self.inner.refresh_beacon();
        }
        self.inner.hub.emit(EngineEvent::Status);
    }

    pub fn set_sharing(&self, enabled: bool) -> Result<(), String> {
        let mut c = self.config();
        c.input.sharing_enabled = enabled;
        self.update_config(c)
    }

    /// "Stay on this PC": edges stop switching PCs (hotkeys and the switcher still work).
    /// "Type on all PCs": every key typed here is typed on every connected PC too (only on the
    /// PC that shares its keyboard).
    pub fn set_broadcast(&self, on: bool) -> Result<(), String> {
        match &*self.inner.service.lock() {
            Some(Service::Host { ctx, .. }) => ctx.router.send(RouterCommand::SetBroadcast(on)),
            _ => return Err("Only the PC that shares its keyboard can type on all PCs.".into()),
        }
        self.inner.hub.emit(EngineEvent::Notice {
            message: if on {
                "Typing on all PCs".into()
            } else {
                "Typing on one PC again".into()
            },
        });
        self.inner.hub.emit(EngineEvent::Status);
        Ok(())
    }

    pub fn set_stay(&self, on: bool) {
        self.inner.router_shared.stay.store(on, Relaxed);
        self.inner.hub.emit(EngineEvent::Status);
    }

    /// Move the pointer straight to a PC: a paired PC's id, or "" for this one.
    pub fn switch_to(&self, machine_id_hex: &str) -> Result<(), String> {
        let guard = self.inner.service.lock();
        let Some(Service::Host { ctx, .. }) = &*guard else {
            return Err("Only the PC that shares its keyboard and mouse can switch.".into());
        };
        let idx = if machine_id_hex.is_empty() {
            flowkvm_screen_layout::HOST
        } else {
            let id = flowkvm_security::unhex::<16>(machine_id_hex).ok_or("unknown PC")?;
            let idx = ctx.machines.lock().index_of(&id).ok_or("unknown PC")?;
            // A PC with a session, or a phone being controlled from here.
            let connected = ctx.controls.lock().contains_key(&id)
                || ctx
                    .machines
                    .lock()
                    .entry_mut(idx)
                    .is_some_and(|e| e.connected);
            if !connected {
                return Err("That PC is not connected.".into());
            }
            idx
        };
        ctx.router.send(RouterCommand::JumpTo(idx));
        Ok(())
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

    /// Swap host and client with the one connected PC: if this PC shares its keyboard and
    /// mouse, it starts using the other PC's instead, and the other way round. Both PCs switch
    /// roles and reconnect by themselves; the pairing stays.
    pub fn reverse_connection(&self) -> Result<(), String> {
        self.inner.reverse_connection()
    }

    /// Whether controllers from other PCs can be played here, and how many controllers are
    /// connected to this PC.
    pub fn gamepad_info(&self) -> (bool, usize) {
        (
            self.inner.platform.gamepads_available(),
            self.inner.platform.read_gamepads().len(),
        )
    }

    /// Install what playing controllers needs (blocking; may ask for permission), then
    /// reconnect so the other PC learns this one can play them now.
    pub fn setup_gamepads(&self) -> Result<(), String> {
        self.inner.platform.setup_gamepads()?;
        let mut info = crate::host::local_peer_info(&*self.inner.platform, false);
        if self.inner.cfg.read().input.two_way {
            info.caps |= flowkvm_protocol::caps::TWO_WAY;
        }
        self.inner
            .send_to_peers(crate::sync::Control::PeerInfo(info));
        Ok(())
    }

    pub fn reconnect(&self) {
        if let Some(Service::Client { ctx, .. }) = &*self.inner.service.lock() {
            ctx.paused.store(false, Relaxed);
            ctx.kick.notify_one();
        }
    }

    /// Open a pairing window and return the code to show (this PC becomes the host). Manual
    /// pairing for networks where PCs can't see each other.
    pub fn start_pairing(&self) -> Result<PairingView, String> {
        self.inner.check_new_pairing("")?;
        self.inner.ensure_role(Role::Host)?;
        self.open_pairing_window(PairingWindow::new(PAIRING_TTL))
    }

    fn open_pairing_window(&self, w: PairingWindow) -> Result<PairingView, String> {
        let guard = self.inner.service.lock();
        let Some(Service::Host { ctx, .. }) = &*guard else {
            return Err("pairing codes are generated on the host".into());
        };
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

    /// Pair with a host using the code it displays (this PC becomes a client). `target` is an address
    /// ("192.168.1.10[:port]") or a discovered machine id; empty = automatic.
    pub fn pair_with(&self, code: &str, target: Option<&str>) -> Result<(), String> {
        self.inner.check_new_pairing("")?;
        self.start_pair(code, target, None)
    }

    fn start_pair(
        &self,
        code: &str,
        target: Option<&str>,
        expect_host: Option<[u8; 32]>,
    ) -> Result<(), String> {
        let code =
            normalize_pairing_code(code).ok_or("the code must be 8 characters (e.g. ABCD-1234)")?;
        self.inner.ensure_role(Role::Client)?;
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
        *ctx.pending_pair.lock() = Some(PendingPair {
            code,
            target,
            expect_host,
        });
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
            _ => {
                let monitors = self.inner.platform.monitors();
                vec![LayoutMachineView {
                    id: "host".into(),
                    name: self.inner.name(),
                    is_host: true,
                    connected: true,
                    x: 0,
                    y: 0,
                    world: monitors
                        .iter()
                        .map(|m| crate::host::WorldRect {
                            x: m.x,
                            y: m.y,
                            w: m.width as i32,
                            h: m.height as i32,
                        })
                        .collect(),
                    monitors,
                    os: crate::config::os_name(flowkvm_protocol::Os::current()),
                }]
            }
        }
    }

    pub fn disabled_edges(&self) -> Vec<DisabledEdge> {
        self.inner.cfg.read().layout.disabled_edges.clone()
    }

    /// Whether the pointer crosses to screens that line up across a gap.
    pub fn cross_gaps(&self) -> bool {
        self.inner.cfg.read().layout.cross_gaps
    }

    /// Host: save machine placements (world offsets) and disabled edges.
    pub fn save_layout(
        &self,
        placements: Vec<PlacementUpdate>,
        disabled_edges: Vec<DisabledEdge>,
        cross_gaps: Option<bool>,
    ) -> Result<(), String> {
        let mut cfg = self.config();
        if let Some(c) = cross_gaps {
            cfg.layout.cross_gaps = c;
        }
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
                    m.screens = p.screens;
                }
                None => cfg.layout.machines.push(MachinePlacement {
                    machine_id: p.id,
                    x: p.x,
                    y: p.y,
                    monitors: Vec::new(),
                    os: None,
                    screens: p.screens,
                }),
            }
        }
        cfg.layout.disabled_edges = disabled_edges;
        if cfg.profiles.auto && !cfg.profiles.list.is_empty() {
            let net = self.inner.network_id();
            let layout = cfg.layout.clone();
            if let Some(p) = cfg.profiles.list.iter_mut().find(|p| p.network == net) {
                p.layout = layout;
            }
        }
        cfg.save(&self.inner.config_path)
            .map_err(|e| e.to_string())?;
        *self.inner.cfg.write() = cfg;
        self.inner.apply_live();
        Ok(())
    }

    /// Recent picture/file transfers (newest first). Cheap: for the progress popup.
    /// Stop a transfer (the Cancel button on its progress card).
    pub fn cancel_transfer(&self, key: &str) {
        self.inner.transfers.cancel(key);
    }

    pub fn transfer_views(&self) -> Vec<crate::transfer::TransferView> {
        self.inner.transfers.views()
    }

    pub fn status(&self) -> StatusSnapshot {
        let i = &self.inner;
        let cfg = i.cfg.read().clone();
        let conn = i.hub.conn.read();
        let owner_idx = i.router_shared.owner.load(Relaxed);
        let mut switch_order = Vec::new();
        let (control_owner, pairing, pairing_in_progress) = match &*i.service.lock() {
            Some(Service::Host { ctx, .. }) => {
                {
                    let t = ctx.machines.lock();
                    let connected = ctx.controls.lock();
                    for m in t.build_layout(&cfg).order_left_to_right() {
                        if m == flowkvm_screen_layout::HOST {
                            switch_order.push(String::new());
                        } else if let Some(e) = t.entries.get(m as usize - 1) {
                            if connected.contains_key(&e.machine_id) || e.connected {
                                switch_order.push(hex(&e.machine_id));
                            }
                        }
                    }
                }
                let p = ctx
                    .pairing
                    .lock()
                    .clone()
                    .filter(|w| w.is_valid() && !w.fleet)
                    .map(|w| PairingView {
                        code: w.display,
                        expires_in_secs: w
                            .expires
                            .saturating_duration_since(Instant::now())
                            .as_secs(),
                    });
                (ctx.machines.lock().name_of(owner_idx, &i.name()), p, false)
            }
            Some(Service::Client { ctx, .. }) => {
                let owner = i
                    .hub
                    .sessions
                    .read()
                    .first()
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| i.name());
                (owner, None, ctx.pending_pair.lock().is_some())
            }
            None => (i.name(), None, false),
        };
        let sessions: Vec<SessionView> = i.hub.sessions.read().iter().map(|s| s.view()).collect();
        let pointer_here = self.pointer_here();
        let (nearby, invites, outgoing) = i.nearby_state(&sessions);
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
            pointer_here,
            control_owner,
            peers: i.store.peer_views(),
            sessions,
            device: i.device(),
            nearby,
            invites,
            outgoing,
            pairing,
            pairing_in_progress,
            uptime_secs: i.started.elapsed().as_secs(),
            local_monitors: i.hub.local_monitors.read().clone(),
            interfaces: list_interfaces(),
            emergency_hotkey: cfg.input.emergency_hotkey.clone(),
            config_dir: i.store.dir().display().to_string(),
            wifi_low_latency: i.hub.wifi_low_latency.read().clone(),
            transfers: i.transfers.views(),
            transfer_links: i.transfers.link_count(),
            received_dir: i.transfers.inbox().display().to_string(),
            disconnected_peers: i
                .hub
                .disconnected
                .read()
                .iter()
                .map(|id| flowkvm_security::hex(id))
                .collect(),
            managed: i.policy.locked(),
            stay: i.router_shared.stay.load(Relaxed),
            broadcast: i.router_shared.broadcast.load(Relaxed),
            virtual_mic: i.hub.virtual_mic.read().clone(),
            virtual_cam: i.hub.virtual_cam.read().clone(),
            auto_stay: i.router_shared.auto_stay.load(Relaxed),
            switch_order,
            wakeable: i
                .store
                .peer_views()
                .into_iter()
                .map(|p| p.machine_id)
                .filter(|id| i.wake.can_wake(id))
                .collect(),
            local_device: {
                let mut d = i.hub.local_device.read().clone();
                d.macs.clear();
                d
            },
        }
    }

    /// Send files or folders to connected PCs right away (they're saved in a folder there):
    /// one PC (hex id) or all. Blocking (walks folders).
    pub fn send_files(
        &self,
        paths: Vec<std::path::PathBuf>,
        to: Option<&str>,
    ) -> Result<(), String> {
        let to = match to {
            Some(h) => Some(flowkvm_security::unhex::<16>(h).ok_or("unknown PC")?),
            None => None,
        };
        let n = self.inner.transfers.send_files(paths, to)?;
        tracing::info!(pcs = n, "sending files");
        Ok(())
    }

    /// Collect logs, settings (no keys), paired PCs (names and fingerprints only) and
    /// connection statistics into a zip in `dir`, for a bug report. Returns its path.
    pub fn diagnostics_bundle(&self, dir: &std::path::Path) -> Result<std::path::PathBuf, String> {
        let st = self.status();
        let peers: String = st
            .peers
            .iter()
            .map(|p| {
                format!(
                    "{}  {:?}  {}  {}
",
                    p.name, p.role, p.fingerprint, p.machine_id
                )
            })
            .collect();
        let summary = format!(
            "FlowKVM {}
PC: {} ({})
Role: {:?}
State: {:?} {}
Last error: {}
Uptime: {} s
",
            st.app_version,
            st.machine_name,
            st.os,
            st.role,
            st.state,
            st.detail,
            st.last_error.clone().unwrap_or_default(),
            st.uptime_secs
        );
        let texts = [
            ("summary.txt", summary),
            ("status.txt", format!("{st:#?}")),
            ("diagnostics.txt", format!("{:#?}", self.diagnostics())),
            ("paired-pcs.txt", peers),
        ];
        crate::bundle::write(self.inner.store.dir(), dir, &texts)
    }

    /// The network this PC is on, as profiles name it.
    pub fn network(&self) -> String {
        self.inner.network_id()
    }

    /// Remember the current arrangement for the network this PC is on (replacing what was
    /// saved for it).
    pub fn save_profile(&self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Give the arrangement a name.".into());
        }
        let net = self.inner.network_id();
        let mut c = self.config();
        c.profiles
            .list
            .retain(|p| p.network != net && p.name != name);
        c.profiles.list.push(crate::config::Profile {
            name: name.to_string(),
            network: net,
            layout: c.layout.clone(),
        });
        self.update_config(c)
    }

    pub fn delete_profile(&self, name: &str) -> Result<(), String> {
        let mut c = self.config();
        c.profiles.list.retain(|p| p.name != name);
        self.update_config(c)
    }

    /// Use a saved arrangement now.
    pub fn apply_profile(&self, name: &str) -> Result<(), String> {
        let mut c = self.config();
        let p = c
            .profiles
            .list
            .iter()
            .find(|p| p.name == name)
            .ok_or("No arrangement with that name.")?;
        c.layout = p.layout.clone();
        self.update_config(c)
    }

    /// Input from the phone remote: goes to the PC that has the pointer (this one, or the PC
    /// this one controls right now).
    /// A phone that this PC's mouse and keyboard can control (Android, with FlowKVM Remote's
    /// control service on): its screen joins the arrangement like another PC's, and the input
    /// meant for it comes out of the returned channel. Only on the PC that shares its keyboard
    /// and mouse. `width` and `height` are the phone's screen in pixels.
    pub fn attach_phone(
        &self,
        id: [u8; 16],
        name: &str,
        width: u32,
        height: u32,
    ) -> Option<(u64, tokio::sync::mpsc::Receiver<crate::router::Outgoing>)> {
        static GENERATIONS: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(1 << 62);
        let guard = self.inner.service.lock();
        let Some(Service::Host { ctx, .. }) = &*guard else {
            return None;
        };
        let idx = ctx.machines.lock().register(id, name);
        if let Some(e) = ctx.machines.lock().entry_mut(idx) {
            e.connected = true;
            e.monitors = vec![flowkvm_protocol::MonitorInfo {
                id: "phone".into(),
                x: 0,
                y: 0,
                width: width.clamp(200, 10_000),
                height: height.clamp(200, 10_000),
                dpi: 96,
                primary: true,
            }];
        }
        let (tx, rx) = tokio::sync::mpsc::channel(crate::router::SESSION_QUEUE);
        let generation = GENERATIONS.fetch_add(1, Relaxed);
        ctx.router.send(RouterCommand::TargetUp {
            idx,
            generation,
            tx,
        });
        ctx.rebuild_layout();
        tracing::info!(%name, width, height, "phone joined the arrangement");
        Some((generation, rx))
    }

    /// The phone isn't controlled any more (it disconnected or turned control off).
    pub fn detach_phone(&self, id: [u8; 16], generation: u64) {
        let guard = self.inner.service.lock();
        let Some(Service::Host { ctx, .. }) = &*guard else {
            return;
        };
        let Some(idx) = ctx.machines.lock().index_of(&id) else {
            return;
        };
        ctx.router
            .send(RouterCommand::TargetDown { idx, generation });
        if let Some(e) = ctx.machines.lock().entry_mut(idx) {
            e.connected = false;
        }
        ctx.rebuild_layout();
    }

    /// A phone's microphone: play it into this PC's virtual cable (like another PC's).
    pub fn play_mic(&self, rate: u32, channels: u16, pcm: Vec<i16>) {
        self.inner.platform.play_mic(rate, channels, pcm);
    }

    /// A phone's camera: show the frame (JPEG) in this PC's virtual camera.
    pub fn show_cam_frame(&self, jpeg: &[u8]) {
        self.inner.platform.show_cam_frame(jpeg);
    }

    /// Record what this PC plays (for a phone that plays it); dropping the result stops it.
    pub fn start_sound_capture(&self, cb: crate::platform::AudioSink) -> Option<Box<dyn Send>> {
        self.inner.platform.start_audio_capture(cb)
    }

    /// Lock this PC (the others follow with "Lock together").
    pub fn lock_screen(&self) {
        let p = self.inner.platform.clone();
        std::thread::spawn(move || {
            p.lock_screen();
        });
    }

    /// Show where the pointer is now, on whichever PC has it (the phone's laser pointer).
    pub fn find_pointer(&self) {
        match &*self.inner.service.lock() {
            Some(Service::Host { ctx, .. }) => ctx.router.send(RouterCommand::FindPointer),
            Some(Service::Client { ctx, .. }) => {
                if let Some(c) = ctx.capture.lock().as_ref() {
                    c.sink.send(RouterCommand::FindPointer);
                }
            }
            None => {}
        }
    }

    /// Text copied lately on any PC, newest first: (text, the PC it was copied on, seconds ago).
    pub fn clipboard_history(&self) -> Vec<(String, String, u64)> {
        self.inner
            .hub
            .clip_history
            .lock()
            .iter()
            .map(|e| (e.text.clone(), e.from.clone(), e.at.elapsed().as_secs()))
            .collect()
    }

    /// Put an entry of the clipboard history back on the clipboard (and so on the other PCs).
    pub fn copy_from_history(&self, i: usize) -> bool {
        let text = self
            .inner
            .hub
            .clip_history
            .lock()
            .get(i)
            .map(|e| e.text.clone());
        match text {
            Some(t) => {
                self.inner.platform.clipboard_write(t);
                true
            }
            None => false,
        }
    }

    /// Forget the clipboard history.
    pub fn clear_clipboard_history(&self) {
        self.inner.hub.clip_history.lock().clear();
    }

    /// The text on this PC's clipboard (it is shared with the other PCs as usual).
    pub fn clipboard_text(&self) -> Option<String> {
        self.inner.platform.clipboard_read(1 << 20)
    }

    /// Put text on this PC's clipboard (it is shared with the other PCs as usual).
    pub fn set_clipboard_text(&self, text: String) {
        self.inner.platform.clipboard_write(text);
    }

    /// This PC's monitors (desktop units: Windows pixels, macOS points).
    pub fn monitors(&self) -> Vec<flowkvm_protocol::MonitorInfo> {
        self.inner.platform.monitors()
    }

    /// "Use a phone as a screen": a JPEG of monitor `id`, at most `max_w` × `max_h`.
    pub fn screen_frame(&self, id: &str, max_w: u32, max_h: u32, quality: u8) -> Option<Vec<u8>> {
        let mon = self.monitors().into_iter().find(|m| m.id == id)?;
        crate::screenview::frame(&*self.inner.platform, &mon, max_w, max_h, quality)
    }

    /// A notification from a phone connected to this PC: shown here if the pointer is here,
    /// and sent to the other PCs (one of them may have it).
    pub fn phone_notification(&self, from: &str, app: &str, title: &str, body: &str) {
        let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>();
        let (from, app, title, body) = (
            cut(from, 60),
            cut(app, 60),
            cut(title, 250),
            cut(body, 1000),
        );
        if !self.inner.cfg.read().app.share_notifications {
            return;
        }
        self.inner.hub.emit(EngineEvent::PeerNotification {
            from: from.clone(),
            app: app.clone(),
            title: title.clone(),
            body: body.clone(),
        });
        self.inner.share_notification(from, app, title, body);
    }

    /// Sleep, restart or shut down every connected PC, then this one.
    pub fn power_all(&self, action: flowkvm_protocol::PowerAction) {
        tracing::info!(?action, "power action for all PCs");
        self.inner
            .send_to_peers(crate::sync::Control::Power(action));
        let p = self.inner.platform.clone();
        // Give the message time to leave before this PC goes.
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            if !p.power(action) {
                tracing::warn!(?action, "power action failed");
            }
        });
    }

    /// The pointer is on this PC right now (always true when no other PC is connected).
    pub fn pointer_here(&self) -> bool {
        let i = &self.inner;
        match &*i.service.lock() {
            Some(Service::Host { .. }) => {
                i.router_shared.owner.load(Relaxed) == flowkvm_state::LOCAL_OWNER
            }
            // A controlled PC: where the PC that shares put it, unless this PC's own mouse
            // (two-way control) took it over to the other PC.
            Some(Service::Client { ctx, .. }) => {
                i.hub.session_count() == 0
                    || (i.hub.pointer_here.load(Relaxed)
                        && ctx.capture.lock().as_ref().is_none_or(|c| {
                            c.state.owner.load(Relaxed) == flowkvm_state::LOCAL_OWNER
                        }))
            }
            None => true,
        }
    }

    pub fn remote_input(&self, events: &[flowkvm_protocol::InputEvent]) {
        use flowkvm_protocol::InputEvent;
        // Pointer moves always go through the router (like this PC's own mouse), so they
        // cross to another PC at a screen edge; everything else follows the pointer.
        // (The router, and whether the pointer is on another PC right now.)
        let router: Option<(Arc<dyn crate::platform::RouterSink>, bool)> =
            match &*self.inner.service.lock() {
                Some(Service::Host { ctx, .. }) => Some((
                    ctx.router.clone(),
                    self.inner.router_shared.owner.load(Relaxed) != flowkvm_state::LOCAL_OWNER,
                )),
                // A controlled PC with two-way control has a router of its own.
                Some(Service::Client { ctx, .. }) => ctx.capture.lock().as_ref().map(|c| {
                    (
                        c.sink.clone(),
                        c.state.owner.load(Relaxed) != flowkvm_state::LOCAL_OWNER,
                    )
                }),
                None => None,
            };
        if let Some((router, remote)) = router {
            let mut local = Vec::new();
            for e in events {
                if matches!(e, InputEvent::Move(_)) || remote {
                    router.send(RouterCommand::Synthetic(*e));
                } else {
                    local.push(*e);
                }
            }
            if !local.is_empty() {
                let mut sink = self.inner.local_sink.lock();
                sink.get_or_insert_with(|| self.inner.platform.input_sink())
                    .inject(&local);
            }
            return;
        }
        let mut sink = self.inner.local_sink.lock();
        sink.get_or_insert_with(|| self.inner.platform.input_sink())
            .inject(events);
    }

    /// Wake a sleeping paired PC (Wake-on-LAN).
    pub fn wake_pc(&self, machine_id_hex: &str) -> Result<(), String> {
        self.inner.wake.wake(machine_id_hex).map(|n| {
            tracing::info!(packets = n, "sent Wake-on-LAN");
        })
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
            backend: i.platform.backend(),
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
            two_way_keys_sent: d.two_way_keys_sent.get(),
            two_way_mouse_sent: d.two_way_mouse_sent.get(),
            two_way_keys_played: d.two_way_keys_played.get(),
            two_way_mouse_played: d.two_way_mouse_played.get(),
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

    fn device(&self) -> DeviceKind {
        // Development only: lets a test instance on a desktop appear as a laptop (and back).
        match std::env::var("FLOWKVM_DEVICE").as_deref() {
            Ok("laptop") => return DeviceKind::Laptop,
            Ok("desktop") => return DeviceKind::Desktop,
            _ => {}
        }
        if self.machine.portable {
            DeviceKind::Laptop
        } else {
            DeviceKind::Desktop
        }
    }

    fn nearby_state(
        &self,
        sessions: &[SessionView],
    ) -> (Vec<NearbyView>, Vec<InviteView>, Option<OutgoingView>) {
        let map = self.discovered.lock();
        let nearby = nearby_views(
            &map,
            |id, fp| {
                self.store
                    .find_by_machine(id)
                    .is_some_and(|p| p.fingerprint == *fp)
            },
            |id| {
                let h = hex(id);
                sessions.iter().any(|s| s.machine_id == h)
            },
        );
        let mut st = self.invites.lock();
        let outgoing = st
            .active_outgoing()
            .map(|o| OutgoingView {
                machine_id: hex(&o.target),
                name: map
                    .get(&o.target)
                    .map(|d| d.beacon.name.clone())
                    .unwrap_or_default(),
                kind: o.kind,
                expires_in_secs: o
                    .expires
                    .saturating_duration_since(Instant::now())
                    .as_secs(),
                security: map
                    .get(&o.target)
                    .map(|d| {
                        flowkvm_security::security_number(
                            &self.store.identity.fingerprint,
                            &d.beacon.fingerprint,
                        )
                    })
                    .unwrap_or_default(),
            })
            .filter(|o| o.kind != InviteKind::Decline);
        let invites = incoming_invites(
            &map,
            &self.store.machine_id,
            &self.store.identity.fingerprint,
            &st,
        );
        (nearby, invites, outgoing)
    }

    fn mark_handled(&self, id: [u8; 16], nonce: u32) {
        let mut st = self.invites.lock();
        if st.handled.len() > 256 {
            st.handled.clear();
            st.notified.clear();
        }
        st.handled.insert((id, nonce));
    }

    /// Switch this PC's role (persisted). Restarts the role service; no-op if unchanged.
    /// Take the other role with `peer` (see [`Engine::reverse_connection`]).
    fn swap_roles_with(self: &Arc<Self>, peer: [u8; 16]) {
        let me = self.cfg.read().role;
        let (new_role, peer_role) = match me {
            Role::Host => (Role::Client, Role::Host),
            Role::Client => (Role::Host, Role::Client),
        };
        let Some(p) = self.store.find_by_machine(&peer) else {
            return;
        };
        // End the current connection before any role changes, so neither PC can connect
        // with one old and one new role (a host that already sees the other PC as its host
        // would refuse it as "not paired").
        self.stop_service();
        let result = self
            .store
            .set_peer_role(&peer, peer_role)
            .map_err(|e| e.to_string())
            .and_then(|_| {
                let mut cfg = self.cfg.read().clone();
                cfg.role = new_role;
                cfg.save(&self.config_path).map_err(|e| e.to_string())?;
                *self.cfg.write() = cfg;
                Ok(())
            });
        let role_now = self.cfg.read().role;
        *self.hub.role.write() = role_now;
        let started = self.start_service();
        self.refresh_beacon();
        self.hub.emit(EngineEvent::Status);
        if let Err(e) = result.and(started) {
            self.hub
                .set_error(format!("Could not swap with {}: {e}", p.name));
            return;
        }
        tracing::info!(peer = %p.name, ?new_role, "connection reversed");
        self.hub.emit(EngineEvent::Notice {
            message: match new_role {
                Role::Host => format!(
                    "Swapped: this PC's keyboard and mouse now control {}.",
                    p.name
                ),
                Role::Client => format!(
                    "Swapped: {}'s keyboard and mouse now control this PC.",
                    p.name
                ),
            },
        });
    }

    fn ensure_role(self: &Arc<Self>, role: Role) -> Result<(), String> {
        if self.cfg.read().role == role {
            return Ok(());
        }
        let mut cfg = self.cfg.read().clone();
        cfg.role = role;
        cfg.save(&self.config_path).map_err(|e| e.to_string())?;
        *self.cfg.write() = cfg;
        tracing::info!(?role, "switching role for a new connection");
        self.stop_service();
        *self.hub.role.write() = role;
        self.start_service()?;
        self.refresh_beacon();
        self.hub.emit(EngineEvent::Status);
        Ok(())
    }

    /// Recompute what this machine announces. Cheap; called on every relevant change and
    /// once a second by the keeper (covers expiries and session count changes).
    fn refresh_beacon(&self) {
        let cfg = self.cfg.read();
        let role = cfg.role;
        let invite = self.invites.lock().active_outgoing().map(|o| Invite {
            target: o.target,
            kind: o.kind,
            nonce: o.nonce,
        });
        let next = Beacon {
            machine_id: self.store.machine_id,
            tcp_port: if role == Role::Host {
                cfg.network.port
            } else {
                0
            },
            fingerprint: self.store.identity.fingerprint,
            name: {
                let n = cfg.machine_name.trim();
                if n.is_empty() {
                    self.machine.name.clone()
                } else {
                    n.to_string()
                }
            },
            role: if role == Role::Host {
                BeaconRole::Host
            } else {
                BeaconRole::Client
            },
            device: self.device(),
            sessions: self.hub.session_count().min(255) as u8,
            invite,
            version: flowkvm_networking::discovery::BEACON_V2,
        };
        drop(cfg);
        self.beacon.send_if_modified(|b| {
            if *b == next {
                false
            } else {
                *b = next;
                true
            }
        });
    }

    /// Start the discovery listener, announcer and beacon keeper. They run for the whole
    /// life of the engine (all roles) and restart only when network settings change.
    fn start_discovery(self: &Arc<Self>) {
        let cfg = self.cfg.read().clone();
        self.refresh_beacon();
        let mut tasks = Vec::new();
        // Keeper: expiries and session-count changes.
        let weak = Arc::downgrade(self);
        tasks.push(self.rt.spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(1));
            loop {
                tick.tick().await;
                let Some(i) = weak.upgrade() else { break };
                i.refresh_beacon();
            }
        }));
        if cfg.network.discovery {
            let bind_ip: Ipv4Addr = cfg
                .network
                .bind_address
                .parse()
                .unwrap_or(Ipv4Addr::UNSPECIFIED);
            let only = (!bind_ip.is_unspecified()).then_some(bind_ip);
            let port = cfg.network.discovery_port;
            let rx = self.beacon.subscribe();
            tasks.push(self.rt.spawn(async move {
                if let Err(e) = run_announcer(port, rx, Duration::from_secs(1), only).await {
                    tracing::warn!(error = %e, "discovery announcer stopped");
                }
            }));
            let weak = Arc::downgrade(self);
            tasks.push(self.rt.spawn(async move {
                let mut l = match bind_listener(port).await {
                    Ok(l) => l,
                    Err(e) => {
                        tracing::warn!(error = %e, "discovery listener unavailable");
                        if let Some(i) = weak.upgrade() {
                            i.hub.emit(EngineEvent::Notice {
                                message: format!(
                                    "Can't see other PCs: UDP port {port} is in use. Another \
                                     copy of FlowKVM may be running."
                                ),
                            });
                        }
                        return;
                    }
                };
                loop {
                    let Ok((beacon, from)) = l.recv().await else {
                        tokio::time::sleep(Duration::from_millis(200)).await;
                        continue;
                    };
                    let Some(i) = weak.upgrade() else { break };
                    i.on_beacon(beacon, from);
                }
            }));
        }
        *self.discovery_tasks.lock() = tasks;
    }

    fn stop_discovery(&self) {
        for t in self.discovery_tasks.lock().drain(..) {
            t.abort();
        }
    }

    fn on_beacon(&self, beacon: Beacon, from: SocketAddr) {
        let Some(seen) = record_beacon(
            &self.discovered,
            &self.invites,
            &self.store.machine_id,
            beacon,
            from,
        ) else {
            return;
        };
        if let Some((name, kind, nonce)) = seen.new_invite {
            if kind == InviteKind::Decline {
                // Only an answer to our own current invite counts.
                let ours = {
                    let mut st = self.invites.lock();
                    let ours = st.outgoing.is_some_and(|o| {
                        o.target == seen.machine_id
                            && o.nonce == nonce
                            && o.kind != InviteKind::Decline
                    });
                    if ours {
                        st.outgoing = None;
                    }
                    ours
                };
                if ours {
                    tracing::info!(by = %name, "invite declined");
                    if let Some(Service::Host { ctx, .. }) = &*self.service.lock() {
                        *ctx.pairing.lock() = None;
                    }
                    self.refresh_beacon();
                    self.hub.emit(EngineEvent::Declined { name });
                    self.hub.emit(EngineEvent::Status);
                }
            } else {
                tracing::info!(from = %name, ?kind, "connection invite received");
                self.hub.emit(EngineEvent::Invite { name, kind });
            }
        }
        if seen.changed {
            self.hub.emit(EngineEvent::Status);
        }
        // A paired host just announced itself: retry now instead of waiting for backoff.
        if seen.role == BeaconRole::Host && self.hub.conn.read().state != ConnState::Connected {
            let paired = self
                .store
                .find_by_machine(&seen.machine_id)
                .is_some_and(|p| p.fingerprint == seen.fingerprint);
            if paired {
                if let Some(Service::Client { ctx, .. }) = &*self.service.lock() {
                    ctx.kick.notify_one();
                }
            }
        }
    }

    /// Close the connect flow once a pairing succeeds: stop announcing the invite and close
    /// the host's pairing window so the code cannot be reused.
    fn spawn_pairing_watcher(self: &Arc<Self>) {
        let mut rx = self.hub.events.subscribe();
        let weak = Arc::downgrade(self);
        let task = self.rt.spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(EngineEvent::PeerSetting { name, on, peer }) => {
                        let Some(i) = weak.upgrade() else { break };
                        // May restart the service, which waits for its tasks: not on the runtime.
                        std::thread::spawn(move || i.apply_peer_setting(&name, on, &peer));
                    }
                    Ok(EngineEvent::SwapRequested { machine_id }) => {
                        let Some(i) = weak.upgrade() else { break };
                        if let Some(id) = flowkvm_security::unhex::<16>(&machine_id) {
                            // Restarting the service waits for its tasks: not on the runtime.
                            std::thread::spawn(move || i.swap_roles_with(id));
                        }
                    }
                    Ok(EngineEvent::Paired { .. }) => {
                        let Some(i) = weak.upgrade() else { break };
                        i.invites.lock().outgoing = None;
                        if let Some(Service::Host { ctx, .. }) = &*i.service.lock() {
                            *ctx.pairing.lock() = None;
                        }
                        i.refresh_beacon();
                        i.hub.emit(EngineEvent::Status);
                    }
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
        // Lives as long as the engine; aborted with the runtime.
        drop(task);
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
            rejected: Default::default(),
            machines: Mutex::new(Default::default()),
            controls: Mutex::new(Default::default()),
            clipboard: ClipboardSync::default(),
            epoch: self.epoch,
            name: self.name(),
            transfers: self.transfers.clone(),
            wake: self.wake.clone(),
            reverse: Mutex::new(None),
            router_state: self.router_shared.clone(),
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
        let c = ctx.clone();
        let hub = self.hub.clone();
        tasks.push(self.rt.spawn(async move {
            while let Some(ev) = ev_rx.recv().await {
                let (to, reason, at) = match ev {
                    RouterEvent::Switched { to, reason, at, .. } => (to, reason, at),
                    RouterEvent::DragAtEdge { to, at } => {
                        let t = c.machines.lock();
                        if let Some(e) = t.entries.get((to as usize).wrapping_sub(1)) {
                            hub.emit(EngineEvent::DragAtEdge {
                                machine_id: hex(&e.machine_id),
                                name: e.name.clone(),
                                x: at.0,
                                y: at.1,
                            });
                        }
                        continue;
                    }
                    RouterEvent::EdgeHint(h) => {
                        let ev = match h {
                            Some(h) => {
                                let name = c
                                    .machines
                                    .lock()
                                    .entries
                                    .get((h.to as usize).wrapping_sub(1))
                                    .map(|e| e.name.clone())
                                    .unwrap_or_default();
                                EngineEvent::EdgeHint {
                                    name: Some(name),
                                    side: format!("{:?}", h.side).to_lowercase(),
                                    x: h.at.0,
                                    y: h.at.1,
                                }
                            }
                            None => EngineEvent::EdgeHint {
                                name: None,
                                side: String::new(),
                                x: 0,
                                y: 0,
                            },
                        };
                        hub.emit(ev);
                        continue;
                    }
                    RouterEvent::LockFromCorner => {
                        let p = c.platform.clone();
                        std::thread::spawn(move || {
                            p.lock_screen();
                        });
                        continue;
                    }
                    RouterEvent::FindPointer { on, at } => {
                        if on == flowkvm_state::LOCAL_OWNER {
                            hub.emit(EngineEvent::FindPointer { x: at.0, y: at.1 });
                        } else {
                            let id = c
                                .machines
                                .lock()
                                .entries
                                .get(on as usize - 1)
                                .map(|e| e.machine_id);
                            if let Some(id) = id {
                                c.tell(id, crate::sync::Control::FindPointer);
                            }
                        }
                        continue;
                    }
                    RouterEvent::BroadcastChanged(on) => {
                        hub.emit(EngineEvent::Notice {
                            message: if on {
                                "Typing on all PCs".into()
                            } else {
                                "Typing on one PC again".into()
                            },
                        });
                        hub.emit(EngineEvent::Status);
                        continue;
                    }
                    RouterEvent::StayChanged(on) => {
                        hub.emit(EngineEvent::Notice {
                            message: if on {
                                "Staying on this PC: edges won't switch PCs".into()
                            } else {
                                "Edges switch PCs again".into()
                            },
                        });
                        hub.emit(EngineEvent::Status);
                        continue;
                    }
                };
                *hub.pointer_on.write() = (to != flowkvm_state::LOCAL_OWNER)
                    .then(|| {
                        c.machines
                            .lock()
                            .entries
                            .get(to as usize - 1)
                            .map(|e| e.machine_id)
                    })
                    .flatten();
                c.tell_pointer(*hub.pointer_on.read());
                if to == flowkvm_state::LOCAL_OWNER
                    && matches!(reason, SwitchReason::Edge | SwitchReason::Jump)
                {
                    hub.emit(EngineEvent::PointerArrived { x: at.0, y: at.1 });
                }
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
        tasks.push(self.spawn_fullscreen_watcher());
        tasks.push(self.spawn_fleet_keeper());
        tasks.push(self.spawn_mic_keeper());
        spawn_gamepad_poller(&ctx, self.router_shared.clone(), self.platform.clone());
        Ok(Service::Host { ctx, tasks })
    }

    fn reverse_connection(self: &Arc<Self>) -> Result<(), String> {
        let sessions = self.hub.sessions.read().clone();
        let s = match sessions.as_slice() {
            [] => return Err("Not connected to another PC.".into()),
            [s] => s.clone(),
            _ => return Err(
                "Several PCs are connected. Disconnect the others first: only two PCs can swap."
                    .into(),
            ),
        };
        let can = s
            .peer_info
            .lock()
            .as_ref()
            .is_some_and(|p| p.caps & flowkvm_protocol::caps::SWAP_ROLES != 0);
        if !can {
            return Err(format!(
                "Update FlowKVM on {} to swap with one click.",
                s.name
            ));
        }
        let peer = s.machine_id;
        match &*self.service.lock() {
            Some(Service::Host { ctx, .. }) => {
                ctx.router.send(RouterCommand::ForceLocal);
                if let Some((_, tx)) = ctx.controls.lock().get(&peer) {
                    tx.try_send(Control::SwapRoles)
                        .map_err(|_| "The connection is busy. Try again.".to_string())?;
                }
            }
            Some(Service::Client { ctx, .. }) => {
                // The host must not be sharing with anyone else.
                let others = self
                    .discovered
                    .lock()
                    .get(&peer)
                    .is_some_and(|d| d.beacon.sessions > 1);
                if others {
                    return Err(format!(
                        "{} also shares its keyboard and mouse with other PCs.",
                        s.name
                    ));
                }
                // Don't reconnect when the host drops this connection to switch roles.
                ctx.paused.store(true, Relaxed);
                ctx.send_control(Control::SwapRoles);
            }
            None => return Err("FlowKVM is not running.".into()),
        }
        let inner = self.clone();
        std::thread::spawn(move || {
            // Let the request reach the other PC before this one restarts its connection.
            std::thread::sleep(Duration::from_millis(400));
            inner.swap_roles_with(peer);
        });
        Ok(())
    }

    fn update_config(self: &Arc<Self>, new: Config) -> Result<(), String> {
        let new = self.policy.apply(&new);
        let old = self.cfg.read().clone();
        // Options that work across PCs are set on the PC that shares: it passes them on. The
        // ones kept the same on every PC (dimming, the clipboard…) go out from any PC.
        let host = matches!(&*self.service.lock(), Some(Service::Host { .. }));
        let shared = crate::config::SHARED_SETTINGS
            .iter()
            .map(|(name, _)| *name)
            .filter(|_| host);
        let changed: Vec<(&str, bool)> = shared
            .chain(crate::config::SYNCED_SETTINGS)
            .filter_map(|name| {
                let v = new.shared_setting(name)?;
                (old.shared_setting(name) != Some(v)).then_some((name, v))
            })
            .collect();
        for (name, on) in &changed {
            self.send_to_peers(crate::sync::Control::Setting(name.to_string(), *on));
        }
        self.apply_config(new)
    }

    /// A connected PC set an option that works across PCs: follow it here. Shared options come
    /// only from the PC that shares; the ones kept the same on every PC come from any PC, and
    /// the sharing PC passes them on to the others. Quietly: no message, Settings just updates.
    fn apply_peer_setting(self: &Arc<Self>, name: &str, on: bool, peer: &str) {
        let host = match &*self.service.lock() {
            Some(Service::Host { .. }) => true,
            Some(Service::Client { .. }) => false,
            None => return,
        };
        let synced = crate::config::SYNCED_SETTINGS.contains(&name);
        if host && !synced {
            return; // only the PC that shares decides
        }
        let mut c = self.cfg.read().clone();
        if c.shared_setting(name) == Some(on) || !c.set_shared_setting(name, on) {
            return; // already so: also what stops a change going round in circles
        }
        tracing::info!(name, on, from = peer, "following a connected PC's setting");
        match self.apply_config(c) {
            Ok(()) => {
                self.hub.emit(EngineEvent::ConfigChanged);
                if host {
                    // The other PCs this one controls follow too (the sender has it already).
                    self.send_to_peers(crate::sync::Control::Setting(name.to_string(), on));
                }
            }
            Err(e) => tracing::warn!(error = %e, name, "couldn't follow a shared setting"),
        }
    }

    fn apply_config(self: &Arc<Self>, new: Config) -> Result<(), String> {
        // Managed settings always win.
        let new = self.policy.apply(&new);
        new.validate()?;
        let old = self.cfg.read().clone();
        if old == new {
            return Ok(());
        }
        new.save(&self.config_path).map_err(|e| e.to_string())?;
        *self.cfg.write() = new.clone();
        let _ = crate::logging::set_level(&new.app.log_level);
        let restart = old.role != new.role
            || old.network != new.network
            || old.machine_name != new.machine_name;
        if restart {
            self.stop_service();
            *self.hub.role.write() = new.role;
            self.start_service()?;
        } else {
            self.apply_live();
            let client = matches!(&*self.service.lock(), Some(Service::Client { .. }));
            self.sync_audio(client);
        }
        if old.network != new.network {
            self.stop_discovery();
            self.start_discovery();
        }
        self.refresh_beacon();
        self.hub.emit(EngineEvent::Status);
        Ok(())
    }

    /// Sound follows the pointer: the controlled PC captures what it plays while the setting
    /// is on.
    fn sync_audio(&self, client: bool) {
        let want = client && self.cfg.read().input.audio_follows_pointer;
        let mut cur = self.audio_capture.lock();
        if want == cur.is_some() {
            return;
        }
        *cur = if want {
            let t = self.transfers.clone();
            let g = self
                .platform
                .start_audio_capture(Box::new(move |rate, ch, s| t.send_audio(rate, ch, s)));
            if g.is_none() {
                tracing::info!("sound can't be captured on this PC");
            }
            g
        } else {
            None
        };
    }

    /// Managed settings may forbid connecting PCs that aren't paired yet.
    fn check_new_pairing(&self, machine_id_hex: &str) -> Result<(), String> {
        if self.policy.allow_new_pairings {
            return Ok(());
        }
        let known = flowkvm_security::unhex::<16>(machine_id_hex)
            .is_some_and(|id| self.store.find_by_machine(&id).is_some());
        if known {
            Ok(())
        } else {
            Err("Your organization doesn't allow connecting new PCs.".into())
        }
    }

    /// Which network this PC is on: the Wi-Fi name, else the subnet of its first adapter.
    fn network_id(&self) -> String {
        if let Some(n) = self.platform.wifi_name() {
            return format!("Wi-Fi: {n}");
        }
        // The adapter of the network the PC is on, not a VPN or virtual machine adapter
        // (their order changes between restarts, which would look like a new network).
        let ifs = list_interfaces();
        main_interface(&ifs)
            .map(|i| {
                let mask = u32::MAX.checked_shl(32 - i.prefix_len as u32).unwrap_or(0);
                let net = std::net::Ipv4Addr::from(u32::from(i.ip) & mask);
                format!("Network {net}/{}", i.prefix_len)
            })
            .unwrap_or_else(|| "No network".into())
    }

    /// Network profiles: on a network with a saved arrangement, use it; also keeps
    /// connected PCs awake while one of them is in use (when that's on).
    fn spawn_profiles_and_power(self: &Arc<Self>) {
        let inner = Arc::downgrade(self);
        let task = self.rt.spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(10));
            let mut last_network = String::new();
            let mut n = 0u64;
            loop {
                tick.tick().await;
                n += 1;
                let Some(i) = inner.upgrade() else { break };
                let cfg = i.cfg.read().clone();
                // Keep awake (older PCs that don't understand the KeepAwake message): someone
                // used a connected PC within the last minute.
                if cfg.input.keep_awake_together && n.is_multiple_of(3) {
                    let busy = i.hub.sessions.read().iter().any(|s| {
                        s.device
                            .lock()
                            .as_ref()
                            .and_then(|d| d.idle_s)
                            .is_some_and(|idle| idle < 60)
                    });
                    if busy {
                        i.platform.wake_display();
                    }
                }
                if !cfg.profiles.auto || cfg.profiles.list.is_empty() {
                    continue;
                }
                let i2 = i.clone();
                let Ok(net) = tokio::task::spawn_blocking(move || i2.network_id()).await else {
                    continue;
                };
                if net == last_network {
                    continue;
                }
                last_network = net.clone();
                if let Some(p) = cfg.profiles.list.iter().find(|p| p.network == net) {
                    if p.layout != cfg.layout {
                        let mut c = cfg.clone();
                        c.layout = p.layout.clone();
                        match i.update_config(c) {
                            Ok(()) => i.hub.emit(EngineEvent::Notice {
                                message: format!(
                                    "Using the \"{}\" arrangement for this network.",
                                    p.name
                                ),
                            }),
                            Err(e) => tracing::warn!(error = %e, "couldn't apply profile"),
                        }
                    }
                }
            }
        });
        self.discovery_tasks.lock().push(task);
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
            discovered: self.discovered.clone(),
            kick: tokio::sync::Notify::new(),
            pending_pair: Mutex::new(None),
            control: Mutex::new(None),
            clipboard: ClipboardSync::default(),
            epoch: self.epoch,
            name: self.name(),
            paused: std::sync::atomic::AtomicBool::new(false),
            transfers: self.transfers.clone(),
            wake: self.wake.clone(),
            capture: Mutex::new(None),
        });
        *self.hub.local_monitors.write() = self.platform.monitors();
        let mut tasks = Vec::new();
        let c = ctx.clone();
        tasks.push(self.rt.spawn(run_client(c)));
        tasks.push(self.spawn_wifi_keeper());
        tasks.push(self.spawn_fleet_keeper());
        tasks.push(self.spawn_mic_keeper());
        self.sync_audio(true);
        Ok(Service::Client {
            ctx,
            tasks,
            injector,
        })
    }

    /// Keep Wi-Fi low-latency mode on exactly while at least one session is connected.
    /// Re-applies every few seconds because Windows only accepts it on a connected adapter
    /// (it is lost when Wi-Fi reconnects).
    /// Reads this PC's battery and Wi-Fi signal now and then and tells the connected PCs.
    fn spawn_device_status(self: &Arc<Self>) {
        let inner = Arc::downgrade(self);
        let task = self.rt.spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(15));
            let mut last_sent = Instant::now();
            loop {
                tick.tick().await;
                let Some(i) = inner.upgrade() else { break };
                let p = i.platform.clone();
                let Ok(d) = tokio::task::spawn_blocking(move || p.device_status()).await else {
                    continue;
                };
                let changed = *i.hub.local_device.read() != d;
                if !changed && last_sent.elapsed() < Duration::from_secs(60) {
                    continue;
                }
                *i.hub.local_device.write() = d.clone();
                last_sent = Instant::now();
                i.send_to_peers(crate::sync::Control::DeviceStatus(d));
                if changed {
                    i.hub.emit(EngineEvent::Status);
                }
            }
        });
        self.discovery_tasks.lock().push(task);
    }

    /// Send a control message to every connected PC.
    fn send_to_peers(&self, c: crate::sync::Control) {
        match &*self.service.lock() {
            Some(Service::Host { ctx, .. }) => ctx.broadcast(c),
            Some(Service::Client { ctx, .. }) => ctx.send_control(c),
            None => {}
        }
    }

    /// Files go slower while someone is using another PC (keyboard and mouse traffic is
    /// flowing), so input never waits behind them.
    fn spawn_transfer_pacing(self: &Arc<Self>) {
        let inner = Arc::downgrade(self);
        let task = self.rt.spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_millis(100));
            let (mut last, mut busy_until) = (0u64, Instant::now());
            loop {
                tick.tick().await;
                let Some(i) = inner.upgrade() else { break };
                // Input forwarded by this PC, or played here from another one.
                let mut n = i.router_shared.forwarded.get();
                if let Some(Service::Client { ctx, .. }) = &*i.service.lock() {
                    n = n.wrapping_add(ctx.inject_stats.injected.get());
                }
                n = n.wrapping_add(i.hub.diag.two_way_mouse_played.get());
                // This PC's own mouse too: a busy transfer must not make it stutter.
                if let Some(h) = i.platform.hook_stats() {
                    n = n.wrapping_add(h.mouse_events);
                }
                if n != last {
                    last = n;
                    busy_until = Instant::now() + Duration::from_millis(400);
                }
                i.transfers
                    .input_busy
                    .store(Instant::now() < busy_until, Relaxed);
            }
        });
        self.discovery_tasks.lock().push(task);
    }

    /// Keep connected PCs awake: while someone uses this PC, tell the others now and then
    /// (and at once when they come back after a break), so their screens turn on and stay on.
    /// Turning it on here is enough: the other PCs follow it whatever their own setting.
    fn spawn_keep_awake(self: &Arc<Self>) {
        let inner = Arc::downgrade(self);
        let task = self.rt.spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(1));
            let mut last_sent: Option<Instant> = None;
            let mut quiet_s = u32::MAX;
            let mut forwarded = 0u64;
            loop {
                tick.tick().await;
                let Some(i) = inner.upgrade() else { break };
                if !i.cfg.read().input.keep_awake_together || i.hub.session_count() == 0 {
                    quiet_s = u32::MAX;
                    continue;
                }
                let idle = i.platform.idle_ms().unwrap_or(u64::MAX);
                // A wake-up another PC asked for isn't someone using this one.
                let woken = i
                    .hub
                    .woken_by_peer
                    .lock()
                    .is_some_and(|t| t.elapsed().as_millis() as u64 <= idle + 500);
                // Input sent to another PC counts too (it may never reach this PC's idle timer).
                let f = i.router_shared.forwarded.get();
                let active = (idle < 1500 && !woken) || f != forwarded;
                forwarded = f;
                if active {
                    if quiet_s >= 10
                        || last_sent.is_none_or(|t| t.elapsed() >= Duration::from_secs(20))
                    {
                        last_sent = Some(Instant::now());
                        i.send_to_peers(crate::sync::Control::KeepAwake);
                    }
                    quiet_s = 0;
                } else {
                    quiet_s = quiet_s.saturating_add(1);
                }
            }
        });
        self.discovery_tasks.lock().push(task);
    }

    /// Notifications shown on this PC go to the PC that has the pointer (where the OS lets
    /// FlowKVM read them).
    fn watch_notifications(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        let ok = self
            .platform
            .watch_notifications(Box::new(move |app, title, body| {
                if let Some(i) = weak.upgrade() {
                    let from = i.name();
                    i.share_notification(from, app, title, body);
                }
            }));
        tracing::info!(ok, "notifications from this PC");
    }

    /// A notification shown here or on a phone connected to this PC: send it to the other PCs
    /// while the pointer is on one of them (each shows it if the pointer is there).
    pub fn share_notification(
        self: &Arc<Self>,
        from: String,
        app: String,
        title: String,
        body: String,
    ) {
        if !self.cfg.read().app.share_notifications || self.hub.session_count() == 0 {
            return;
        }
        // FlowKVM's own (including the ones it shows for other PCs) aren't passed on.
        if app.to_lowercase().contains("flowkvm") {
            return;
        }
        if self
            .hub
            .last_peer_notification
            .lock()
            .as_ref()
            .is_some_and(|(t, at)| *t == title && at.elapsed() < Duration::from_secs(5))
        {
            return;
        }
        self.send_to_peers(crate::sync::Control::Notify {
            from,
            app,
            title,
            body,
        });
    }

    /// "Screens off together": when this PC, in use until now, starts its screensaver or turns
    /// its screen off by itself, the connected PCs turn theirs off too. Not passed on when
    /// another PC turned this one's off (that PC already told the others).
    fn spawn_screens_off(self: &Arc<Self>) {
        let inner = Arc::downgrade(self);
        let task = self.rt.spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(3));
            let mut was = true; // don't send for a screen that was already off at start
            loop {
                tick.tick().await;
                let Some(i) = inner.upgrade() else { break };
                if !i.cfg.read().input.screens_off_together || i.hub.session_count() == 0 {
                    was = true;
                    continue;
                }
                let p = i.platform.clone();
                let resting = tokio::task::spawn_blocking(move || p.screen_resting())
                    .await
                    .unwrap_or(false);
                let by_peer = i
                    .hub
                    .screen_off_by_peer
                    .lock()
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(60));
                // Input sent to another PC means someone is using the PCs.
                let idle = i.platform.idle_ms().unwrap_or(u64::MAX);
                if resting && !was && !by_peer && idle >= crate::sync::SCREEN_OFF_IDLE_MS {
                    tracing::info!("screen off here: turning the other PCs' screens off");
                    i.send_to_peers(crate::sync::Control::Power(
                        flowkvm_protocol::PowerAction::ScreenOff,
                    ));
                }
                was = resting;
            }
        });
        self.discovery_tasks.lock().push(task);
    }

    /// "Stay on this PC while a full-screen app is in front": checks the foreground window.
    /// Pre-paired fleets (`network.fleet_code`): the PC that shares keeps a pairing window
    /// open with the fleet's code (re-opened a few seconds after each attempt, so the code
    /// can't be guessed quickly); a controlled PC that has no PC yet pairs with it.
    fn spawn_fleet_keeper(self: &Arc<Self>) -> JoinHandle<()> {
        let inner = Arc::downgrade(self);
        self.rt.spawn(async move {
            let mut tick = tokio::time::interval(FLEET_TICK);
            loop {
                tick.tick().await;
                let Some(i) = inner.upgrade() else { break };
                i.fleet_tick();
            }
        })
    }

    /// Microphone sharing: keeps asking the chosen PC for its microphone (it may reconnect),
    /// and notices a virtual cable being installed.
    fn spawn_mic_keeper(self: &Arc<Self>) -> JoinHandle<()> {
        let inner = Arc::downgrade(self);
        self.rt.spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(2));
            let mut n: u32 = 0;
            loop {
                tick.tick().await;
                let Some(i) = inner.upgrade() else { break };
                let (from, cam_from) = {
                    let c = i.cfg.read();
                    (
                        flowkvm_security::unhex::<16>(&c.input.mic_from),
                        flowkvm_security::unhex::<16>(&c.input.cam_from),
                    )
                };
                // Looking for the cable lists every sound device: not too often.
                if n.is_multiple_of(5) || from.is_some() || cam_from.is_some() {
                    let platform = i.platform.clone();
                    let (cable, vcam) = tokio::task::spawn_blocking(move || {
                        (
                            platform.virtual_mic().map(|(_, mic)| mic),
                            platform.virtual_cam(),
                        )
                    })
                    .await
                    .unwrap_or((None, None));
                    let changed =
                        *i.hub.virtual_mic.read() != cable || *i.hub.virtual_cam.read() != vcam;
                    if changed {
                        *i.hub.virtual_mic.write() = cable;
                        *i.hub.virtual_cam.write() = vcam;
                        i.hub.emit(EngineEvent::Status);
                    }
                }
                n = n.wrapping_add(1);
                let usable = i.hub.virtual_mic.read().is_some();
                i.transfers.use_mic_from(from.filter(|_| usable));
                let usable = i.hub.virtual_cam.read().is_some();
                i.transfers.use_cam_from(cam_from.filter(|_| usable));
            }
        })
    }

    fn fleet_tick(&self) {
        let raw = self.cfg.read().network.fleet_code.clone();
        if raw.trim().is_empty() {
            return;
        }
        let Some(code) = normalize_pairing_code(&raw) else {
            tracing::warn!("fleet_code must be 8 characters (e.g. ABCD-1234); ignoring it");
            return;
        };
        match &*self.service.lock() {
            Some(Service::Host { ctx, .. }) => {
                let mut w = ctx.pairing.lock();
                // Leave a window someone opened by hand alone.
                if w.as_ref().is_none_or(|w| !w.is_valid()) {
                    *w = Some(PairingWindow {
                        display: format!("{}-{}", &code[..4], &code[4..]),
                        normalized: code,
                        expires: Instant::now() + FLEET_TICK * 3,
                        expect_peer: None,
                        fleet: true,
                    });
                }
            }
            Some(Service::Client { ctx, .. }) => {
                let has_host = self.store.peers().iter().any(|p| p.role == Role::Host);
                if !has_host && ctx.pending_pair.lock().is_none() {
                    tracing::info!("fleet: pairing with the PC that shares");
                    *ctx.pending_pair.lock() = Some(PendingPair {
                        code,
                        target: None,
                        expect_host: None,
                    });
                    ctx.paused.store(false, Relaxed);
                    ctx.kick.notify_one();
                }
            }
            None => {}
        }
    }

    fn spawn_fullscreen_watcher(self: &Arc<Self>) -> JoinHandle<()> {
        let inner = Arc::downgrade(self);
        self.rt.spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_millis(700));
            loop {
                tick.tick().await;
                let Some(i) = inner.upgrade() else { break };
                let (full, apps) = {
                    let c = i.cfg.read();
                    (c.input.stay_in_fullscreen, c.input.stay_apps.clone())
                };
                let connected = i.hub.session_count() > 0;
                let on = connected
                    && ((full && i.platform.foreground_is_fullscreen())
                        || (!apps.is_empty()
                            && i.platform
                                .foreground_app()
                                .is_some_and(|a| flowkvm_input_windows::app_listed(&apps, &a))));
                let was = i.router_shared.auto_stay.swap(on, Relaxed);
                if was != on {
                    tracing::info!(on, "full-screen or chosen app in front: staying on this PC");
                    i.hub.emit(EngineEvent::Status);
                }
            }
        })
    }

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
        self.sync_audio(false);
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
                // Stop the connection manager from reconnecting while it is torn down.
                ctx.paused.store(true, Relaxed);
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

    /// This PC was locked: tell the others, unless "Lock together" is off or the lock came
    /// from another PC.
    fn should_pass_lock_on(&self) -> bool {
        if !self.cfg.read().input.lock_together {
            return false;
        }
        let recent = self
            .hub
            .locked_by_peer
            .lock()
            .take()
            .is_some_and(|t| t.elapsed() < Duration::from_secs(10));
        !recent
    }

    fn apply_live(&self) {
        let cfg = self.cfg.read().clone();
        match &*self.service.lock() {
            Some(Service::Host { ctx, .. }) => {
                ctx.router
                    .send(RouterCommand::SetOptions(router_options(&cfg)));
                // Also tells the controlled PCs where their screens are (two-way control).
                ctx.rebuild_layout();
            }
            Some(Service::Client { ctx, .. }) if !cfg.input.two_way => {
                crate::client::stop_capture(ctx);
            }
            _ => {}
        }
        self.router_shared
            .sharing
            .store(cfg.input.sharing_enabled, Relaxed);
    }
}

/// Game controllers: while another PC has the pointer, read this PC's controllers and send
/// what changes to that PC (sticks and buttons go neutral there when the pointer leaves).
fn spawn_gamepad_poller(
    ctx: &Arc<HostCtx>,
    shared: Arc<RouterShared>,
    platform: Arc<dyn Platform>,
) {
    let weak = Arc::downgrade(ctx);
    let _ = std::thread::Builder::new()
        .name("flowkvm-gamepad-poll".into())
        .spawn(move || {
            let mut last: [Option<flowkvm_protocol::GamepadState>; 4] = [None; 4];
            let mut target: Option<[u8; 16]> = None;
            loop {
                let Some(ctx) = weak.upgrade() else { break };
                let send = |to: &[u8; 16], g: flowkvm_protocol::GamepadState| {
                    if let Some((_, tx)) = ctx.controls.lock().get(to) {
                        let _ = tx.try_send(Control::Gamepad(g));
                    }
                };
                let owner = shared.owner.load(Relaxed);
                let enabled = ctx.cfg.read().input.share_gamepads;
                let now_target = (enabled && owner != flowkvm_state::LOCAL_OWNER)
                    .then(|| {
                        ctx.machines
                            .lock()
                            .entries
                            .get(owner as usize - 1)
                            .map(|e| e.machine_id)
                    })
                    .flatten();
                if now_target != target {
                    // Leave nothing pressed on the PC the pointer left.
                    if let Some(old) = target {
                        for g in last.iter().flatten() {
                            send(&old, flowkvm_protocol::GamepadState::neutral(g.index));
                        }
                    }
                    last = [None; 4];
                    target = now_target;
                }
                let Some(to) = target else {
                    drop(ctx);
                    std::thread::sleep(Duration::from_millis(if enabled { 30 } else { 300 }));
                    continue;
                };
                let pads = platform.read_gamepads();
                for slot in 0..4u8 {
                    let now = pads.iter().find(|g| g.index == slot).copied();
                    let prev = last[slot as usize];
                    match (now, prev) {
                        (Some(g), p) if p != Some(g) => send(&to, g),
                        (None, Some(_)) => send(&to, flowkvm_protocol::GamepadState::neutral(slot)),
                        _ => {}
                    }
                    last[slot as usize] = now;
                }
                drop(ctx);
                std::thread::sleep(Duration::from_millis(4));
            }
        });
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
        match (&*svc, ev.clone()) {
            (Some(Service::Host { ctx, .. }), SysEvent::DisplayChanged) => {
                tracing::info!("display topology changed");
                ctx.set_host_monitors(inner.platform.monitors());
            }
            (Some(Service::Host { ctx, .. }), SysEvent::SessionLocked | SysEvent::Suspending) => {
                ctx.router.send(RouterCommand::ForceLocal);
                if ev == SysEvent::SessionLocked && inner.should_pass_lock_on() {
                    ctx.broadcast(crate::sync::Control::LockScreen);
                }
            }
            (Some(Service::Client { ctx, .. }), SysEvent::SessionLocked) => {
                if inner.should_pass_lock_on() {
                    ctx.send_control(crate::sync::Control::LockScreen);
                }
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
    // Let an app finish putting all its formats on the clipboard, but keep it near-instant:
    // older settings files may hold a longer value.
    tokio::time::sleep(Duration::from_millis(debounce.min(50))).await;
    let platform = inner.platform.clone();
    let i2 = inner.clone();
    let _ = tokio::task::spawn_blocking(move || {
        use flowkvm_input_windows::ClipboardContent;
        let current = || {
            let svc = i2.service.lock();
            match &*svc {
                Some(Service::Host { ctx, .. }) => {
                    ctx.clipboard.debounce_generation.load(Relaxed) == sync_gen
                }
                Some(Service::Client { ctx, .. }) => {
                    ctx.clipboard.debounce_generation.load(Relaxed) == sync_gen
                }
                None => false,
            }
        };
        if !current() {
            return; // a newer change is pending
        }
        let mut limits = i2.transfers.limits();
        limits.max_text_bytes = max;
        let Some(content) = platform.clipboard_read_content(limits) else {
            return;
        };
        // Text (also the text copied with a picture) goes over the input session: small, and
        // understood by every FlowKVM version.
        let rich = i2.cfg.read().clipboard.rich_text;
        let (text, html) = match &content {
            ClipboardContent::Text(t) => (Some(t.clone()), None),
            ClipboardContent::Html { text, html } => {
                (Some(text.clone()), rich.then(|| html.clone()))
            }
            ClipboardContent::Image { text, .. } => (text.clone(), None),
            ClipboardContent::Files(_) => (None, None),
        };
        if let Some(t) = text {
            i2.hub.remember_clip(&t, &i2.name());
            let svc = i2.service.lock();
            match &*svc {
                Some(Service::Host { ctx, .. }) => {
                    if let Some(t) = ctx.clipboard.accept_local_text(t) {
                        crate::host::on_local_clipboard(ctx, t, html);
                    }
                }
                Some(Service::Client { ctx, .. }) => {
                    if let Some(t) = ctx.clipboard.accept_local_text(t) {
                        ctx.send_control(Control::Clipboard(t, html));
                    }
                }
                None => {}
            }
        }
        // Pictures and files: second connection (peers 0.3+). Folder walking happens here,
        // outside the service lock.
        let rich_kind = matches!(
            content,
            ClipboardContent::Image { .. } | ClipboardContent::Files(_)
        );
        if rich_kind && i2.transfers.link_count() > 0 {
            i2.transfers.share_local(content);
        }
    })
    .await;
}

/// Windows build number (0 when unknown or not on Windows). 22000+ is Windows 11.
pub fn windows_build() -> u32 {
    #[cfg(windows)]
    {
        let os = flowkvm_input_windows::os_description();
        os.rsplit("build ")
            .next()
            .and_then(|s| s.trim_end_matches(')').trim().parse().ok())
            .unwrap_or(0)
    }
    #[cfg(not(windows))]
    {
        0
    }
}

/// Adapters of virtual machines, containers and VPNs, which don't say what network the PC is on.
fn is_virtual_adapter(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [
        "vethernet",
        "wsl",
        "hyper-v",
        "virtualbox",
        "vbox",
        "vmware",
        "vmnet",
        "docker",
        "br-",
        "virbr",
        "veth",
        "tailscale",
        "zerotier",
        "wireguard",
        "wg",
        "tun",
        "tap",
        "utun",
        "openvpn",
        "nordlynx",
        "loopback",
        "bridge",
        "npcap",
    ]
    .iter()
    .any(|k| n.starts_with(k) || n.contains(&format!(" {k}")) || n.contains(&format!("({k}")))
}

/// The adapter that says which network this PC is on: a real adapter with a private
/// address, ordered by name so the choice is the same every time.
fn main_interface(
    ifs: &[flowkvm_networking::discovery::InterfaceInfo],
) -> Option<&flowkvm_networking::discovery::InterfaceInfo> {
    let mut real: Vec<_> = ifs
        .iter()
        .filter(|i| !is_virtual_adapter(&i.name))
        .collect();
    real.sort_by_key(|i| (!i.ip.is_private(), i.name.clone()));
    real.first().copied().or(ifs.first())
}

#[cfg(test)]
mod network_tests {
    use super::*;
    use flowkvm_networking::discovery::InterfaceInfo;

    fn i(name: &str, ip: [u8; 4]) -> InterfaceInfo {
        InterfaceInfo {
            name: name.into(),
            ip: ip.into(),
            broadcast: None,
            prefix_len: 24,
        }
    }

    #[test]
    fn the_network_is_named_by_the_real_adapter() {
        let ifs = vec![
            i("vEthernet (WSL)", [172, 20, 0, 1]),
            i("Tailscale", [100, 64, 0, 3]),
            i("Wi-Fi", [192, 168, 1, 20]),
        ];
        assert_eq!(main_interface(&ifs).unwrap().name, "Wi-Fi");
        let ifs = vec![i("docker0", [172, 17, 0, 1]), i("enp3s0", [10, 0, 0, 5])];
        assert_eq!(main_interface(&ifs).unwrap().name, "enp3s0");
        assert!(is_virtual_adapter("VMware Network Adapter VMnet8"));
        assert!(!is_virtual_adapter("Ethernet"));
    }
}
