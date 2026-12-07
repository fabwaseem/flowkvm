//! Engine state shared with the UI. Updated from network tasks (never from the hook thread,
//! which only touches atomics in `RouterShared`).

use flowkvm_diagnostics::{Counter, LatencyWindow, Percentiles};
use flowkvm_protocol::{ClientStats, MonitorInfo, Role};
use parking_lot::RwLock;
use serde::Serialize;
use std::time::Instant;
use tokio::sync::broadcast;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnState {
    Disconnected,
    Discovering,
    Pairing,
    Connecting,
    Connected,
    Reconnecting,
    Error,
}

/// Events pushed to the UI.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EngineEvent {
    Status,
    ControlChanged {
        owner: String,
        reason: String,
    },
    Paired {
        name: String,
    },
    /// Another PC asks to connect with this one (show the window and the prompt).
    Invite {
        name: String,
        kind: flowkvm_networking::discovery::InviteKind,
    },
    /// The PC this one invited declined.
    Declined {
        name: String,
    },
    Error {
        message: String,
    },
    Notice {
        message: String,
    },
    /// The connected PC asked to swap host and client (hex machine id). Handled by the engine.
    SwapRequested {
        machine_id: String,
    },
    /// Files may be dragged against the edge toward this PC (hex id): the app shows a drop zone
    /// at (x, y) that sends them there.
    DragAtEdge {
        machine_id: String,
        name: String,
        x: i32,
        y: i32,
    },
    /// The pointer just arrived on this PC from another one (local coordinates): the app
    /// briefly highlights it.
    PointerArrived {
        x: i32,
        y: i32,
    },
    /// The pointer is near an edge that leads to PC `name` ("left", "right", "top", "bottom";
    /// the edge point next to the pointer); `name` None: hide it.
    EdgeHint {
        name: Option<String>,
        side: String,
        x: i32,
        y: i32,
    },
    /// Show where the pointer is on this PC (Ctrl tapped on its own or the mouse shaken):
    /// physical pixels on Windows and Linux, points on macOS.
    FindPointer {
        x: i32,
        y: i32,
    },
    /// Settings changed without the settings page (the sharing PC set a shared option):
    /// the page reloads them.
    ConfigChanged,
    /// A notification from another PC or a phone: shown here if the pointer is on this PC.
    PeerNotification {
        from: String,
        app: String,
        title: String,
        body: String,
    },
    /// A connected PC changed an option that works across PCs (handled by the engine).
    PeerSetting {
        name: String,
        on: bool,
        peer: String,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionView {
    pub machine_id: String,
    pub name: String,
    pub peer_address: String,
    pub local_address: String,
    pub connected_secs: u64,
    pub peer_version: String,
    pub rtt: Percentiles,
    pub client_stats: ClientStats,
    /// Operating system the peer reported (protocol 2+); "unknown" for older peers.
    pub peer_os: flowkvm_protocol::Os,
    /// Why the peer can't do something (e.g. a missing macOS permission); empty if all is well.
    pub peer_detail: String,
    /// The peer can swap host and client with this PC in one click.
    pub can_swap: bool,
    /// Battery and Wi-Fi signal the peer reported (FlowKVM 0.7+).
    pub device: Option<flowkvm_protocol::DeviceStatus>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiscoveredView {
    pub machine_id: String,
    pub name: String,
    pub address: String,
    pub fingerprint: String,
    pub paired: bool,
    pub seen_secs_ago: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PairingView {
    pub code: String,
    pub expires_in_secs: u64,
}

/// Live per-session data kept by the role services.
pub struct LiveSession {
    pub machine_id: [u8; 16],
    pub session_id: u64,
    pub name: String,
    pub peer_address: String,
    pub local_address: String,
    pub since: Instant,
    pub peer_version: String,
    pub rtt: LatencyWindow,
    pub client_stats: parking_lot::Mutex<ClientStats>,
    /// Sent by protocol 2 peers right after the handshake.
    pub peer_info: parking_lot::Mutex<Option<flowkvm_protocol::PeerInfo>>,
    pub device: parking_lot::Mutex<Option<flowkvm_protocol::DeviceStatus>>,
    /// Two-way control: input from this peer is being played on this PC.
    pub reverse_begun: std::sync::atomic::AtomicBool,
}

impl LiveSession {
    /// The peer announced capability `bit` ([`flowkvm_protocol::caps`]).
    pub fn peer_can(&self, bit: u32) -> bool {
        self.peer_info
            .lock()
            .as_ref()
            .is_some_and(|i| i.caps & bit != 0)
    }
}

impl LiveSession {
    pub fn view(&self) -> SessionView {
        let info = self.peer_info.lock().clone();
        SessionView {
            machine_id: flowkvm_security::hex(&self.machine_id),
            name: self.name.clone(),
            peer_address: self.peer_address.clone(),
            local_address: self.local_address.clone(),
            connected_secs: self.since.elapsed().as_secs(),
            peer_version: self.peer_version.clone(),
            rtt: self.rtt.percentiles(),
            client_stats: *self.client_stats.lock(),
            peer_os: info.as_ref().map(|i| i.os).unwrap_or_default(),
            can_swap: info
                .as_ref()
                .is_some_and(|i| i.caps & flowkvm_protocol::caps::SWAP_ROLES != 0),
            peer_detail: info.map(|i| i.detail).unwrap_or_default(),
            device: self.device.lock().clone().map(|mut d| {
                d.macs.clear();
                d
            }),
        }
    }
}

pub struct ConnInfo {
    pub state: ConnState,
    pub detail: String,
    pub last_error: Option<String>,
    pub listen_address: String,
}

/// Network-path diagnostics (atomics + windows).
pub struct NetDiag {
    pub capture_to_send: LatencyWindow,
    pub reconnect_ms: LatencyWindow,
    pub frames_sent: Counter,
    pub frames_received: Counter,
    pub bytes_sent: Counter,
    pub stale_frames: Counter,
    pub reconnects: Counter,
    pub handshake_failures: Counter,
    pub session_timeouts: Counter,
    pub inject_queue_overflows: Counter,
    pub clipboard_sent: Counter,
    pub clipboard_received: Counter,
    /// Two-way control: this PC's own keys and mouse events sent to the PC that shares.
    pub two_way_keys_sent: Counter,
    pub two_way_mouse_sent: Counter,
    /// Two-way control: keys and mouse events from the controlled PC played here.
    pub two_way_keys_played: Counter,
    pub two_way_mouse_played: Counter,
}

impl Default for NetDiag {
    fn default() -> Self {
        Self {
            capture_to_send: LatencyWindow::new(8192),
            reconnect_ms: LatencyWindow::new(64),
            frames_sent: Counter::new(),
            frames_received: Counter::new(),
            bytes_sent: Counter::new(),
            stale_frames: Counter::new(),
            reconnects: Counter::new(),
            handshake_failures: Counter::new(),
            session_timeouts: Counter::new(),
            inject_queue_overflows: Counter::new(),
            clipboard_sent: Counter::new(),
            clipboard_received: Counter::new(),
            two_way_keys_sent: Counter::new(),
            two_way_mouse_sent: Counter::new(),
            two_way_keys_played: Counter::new(),
            two_way_mouse_played: Counter::new(),
        }
    }
}

pub struct StatusHub {
    pub conn: RwLock<ConnInfo>,
    pub sessions: RwLock<Vec<std::sync::Arc<LiveSession>>>,
    pub diag: NetDiag,
    pub events: broadcast::Sender<EngineEvent>,
    pub role: RwLock<Role>,
    pub local_monitors: RwLock<Vec<MonitorInfo>>,
    /// Wi-Fi adapters currently in low-latency mode (empty = off / not applicable).
    pub wifi_low_latency: RwLock<Vec<String>>,
    /// Paired PCs whose last connection was ended on purpose (Disconnect), until they
    /// connect again: shown as "Disconnected", not "Connecting…".
    pub disconnected: RwLock<std::collections::HashSet<[u8; 16]>>,
    /// This PC's battery, Wi-Fi signal and adapters (refreshed every few seconds).
    pub local_device: RwLock<flowkvm_protocol::DeviceStatus>,
    /// Paired PCs that can be woken with Wake-on-LAN (hex ids).
    pub wakeable: RwLock<Vec<String>>,
    /// When this PC was last locked because another PC asked: that lock isn't passed on.
    pub locked_by_peer: parking_lot::Mutex<Option<Instant>>,
    /// The paired PC that has the pointer right now (on the PC that shares), if not this one.
    pub pointer_on: RwLock<Option<[u8; 16]>>,
    /// On a controlled PC: the PC that shares says the pointer is here (true when it hasn't
    /// said otherwise, or isn't connected).
    pub pointer_here: std::sync::atomic::AtomicBool,
    /// Text copied lately on any PC, newest first.
    pub clip_history: parking_lot::Mutex<std::collections::VecDeque<ClipEntry>>,
    /// The microphone apps here choose to use another PC's microphone (the virtual cable's
    /// recording end), when one is installed.
    pub virtual_mic: RwLock<Option<String>>,
    /// The camera apps here choose to use another PC's camera, when one is installed.
    pub virtual_cam: RwLock<Option<String>>,
    /// When another PC last asked this one to keep its screen on (that wake-up isn't someone
    /// using this PC, so it isn't passed back).
    pub woken_by_peer: parking_lot::Mutex<Option<Instant>>,
    /// When another PC last turned this one's screen off ("Screens off together").
    /// The last notification shown from another PC (its title, and when): this PC's own
    /// notification watcher doesn't send it back.
    pub last_peer_notification: parking_lot::Mutex<Option<(String, Instant)>>,
    pub screen_off_by_peer: parking_lot::Mutex<Option<Instant>>,
}

impl StatusHub {
    pub fn new(role: Role) -> Self {
        Self {
            conn: RwLock::new(ConnInfo {
                state: ConnState::Disconnected,
                detail: String::new(),
                last_error: None,
                listen_address: String::new(),
            }),
            sessions: RwLock::new(Vec::new()),
            diag: NetDiag::default(),
            events: broadcast::channel(256).0,
            role: RwLock::new(role),
            local_monitors: RwLock::new(Vec::new()),
            wifi_low_latency: RwLock::new(Vec::new()),
            disconnected: RwLock::new(std::collections::HashSet::new()),
            local_device: RwLock::new(Default::default()),
            wakeable: RwLock::new(Vec::new()),
            locked_by_peer: parking_lot::Mutex::new(None),
            pointer_on: RwLock::new(None),
            pointer_here: std::sync::atomic::AtomicBool::new(true),
            clip_history: Default::default(),
            virtual_mic: RwLock::new(None),
            virtual_cam: RwLock::new(None),
            woken_by_peer: Default::default(),
            screen_off_by_peer: Default::default(),
            last_peer_notification: Default::default(),
        }
    }

    /// A paired PC's connection was ended on purpose (by either side).
    pub fn mark_disconnected(&self, id: [u8; 16]) {
        self.disconnected.write().insert(id);
        self.emit(EngineEvent::Status);
    }

    pub fn emit(&self, e: EngineEvent) {
        let _ = self.events.send(e);
    }

    pub fn set_state(&self, state: ConnState, detail: impl Into<String>) {
        let detail = detail.into();
        let changed = {
            let mut c = self.conn.write();
            let changed = c.state != state || c.detail != detail;
            c.state = state;
            c.detail = detail;
            if state == ConnState::Connected {
                c.last_error = None;
            }
            changed
        };
        if changed {
            self.emit(EngineEvent::Status);
        }
    }

    pub fn set_error(&self, msg: impl Into<String>) {
        let msg = msg.into();
        self.conn.write().last_error = Some(msg.clone());
        self.emit(EngineEvent::Error { message: msg });
    }

    pub fn add_session(&self, s: std::sync::Arc<LiveSession>) {
        self.disconnected.write().remove(&s.machine_id);
        let mut v = self.sessions.write();
        v.retain(|x| x.machine_id != s.machine_id);
        v.push(s);
        drop(v);
        self.emit(EngineEvent::Status);
    }

    pub fn remove_session(&self, session_id: u64) {
        self.sessions.write().retain(|x| x.session_id != session_id);
        self.emit(EngineEvent::Status);
    }

    pub fn session_count(&self) -> usize {
        self.sessions.read().len()
    }

    /// Store a peer's PeerInfo on its live session.
    pub fn set_peer_device(&self, session_id: u64, d: flowkvm_protocol::DeviceStatus) {
        if let Some(s) = self
            .sessions
            .read()
            .iter()
            .find(|s| s.session_id == session_id)
        {
            let mut cur = s.device.lock();
            if cur.as_ref() == Some(&d) {
                return;
            }
            *cur = Some(d);
        }
        self.emit(EngineEvent::Status);
    }

    pub fn set_peer_info(&self, session_id: u64, info: flowkvm_protocol::PeerInfo) {
        if let Some(s) = self
            .sessions
            .read()
            .iter()
            .find(|s| s.session_id == session_id)
        {
            *s.peer_info.lock() = Some(info);
        }
        self.emit(EngineEvent::Status);
    }
}

/// Clipboard history: how many entries are kept, and how much of each.
pub const CLIP_HISTORY: usize = 25;
const CLIP_HISTORY_BYTES: usize = 256 * 1024;

/// Text that was on the clipboard of one of the PCs.
#[derive(Debug, Clone)]
pub struct ClipEntry {
    pub text: String,
    /// The PC it was copied on.
    pub from: String,
    pub at: Instant,
}

impl StatusHub {
    /// Remember copied text (newest first; copying the same text again moves it to the top).
    pub fn remember_clip(&self, text: &str, from: &str) {
        if text.trim().is_empty() || text.len() > CLIP_HISTORY_BYTES {
            return;
        }
        let mut h = self.clip_history.lock();
        // Text that just arrived from another PC is also "copied here" a moment later, when
        // it lands on this PC's clipboard: keep where it came from.
        if h.iter()
            .any(|e| e.text == text && e.at.elapsed() < std::time::Duration::from_secs(3))
        {
            return;
        }
        h.retain(|e| e.text != text);
        h.push_front(ClipEntry {
            text: text.to_string(),
            from: from.to_string(),
            at: Instant::now(),
        });
        h.truncate(CLIP_HISTORY);
    }
}
