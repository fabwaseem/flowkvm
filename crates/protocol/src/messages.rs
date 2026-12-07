use crate::codec::{ByteReader, ByteWriter};
use crate::input::*;
use crate::keys::{self, KEY_BITSET_BYTES};
use crate::{
    MessageType, ProtocolError, Result, MAX_CHUNK_BYTES, MAX_CLIPBOARD_BYTES, MAX_CLIP_ENTRIES,
    MAX_CLIP_PATH_BYTES, MAX_MONITORS, MAX_NAME_BYTES,
};
use serde::{Deserialize, Serialize};

/// Role advertised in HELLO.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[repr(u8)]
pub enum Role {
    Host = 0,
    Client = 1,
}

impl Role {
    fn from_u8(v: u8) -> Result<Self> {
        match v {
            0 => Ok(Role::Host),
            1 => Ok(Role::Client),
            _ => Err(ProtocolError::InvalidField("role")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hello {
    pub min_version: u8,
    pub max_version: u8,
    pub role: Role,
    pub machine_id: [u8; 16],
    pub nonce: [u8; 32],
    pub name: String,
    pub app_version: String,
    /// What this connection is for. 0 = the input session; [`PURPOSE_TRANSFER`] = the bulk
    /// connection for pictures and files. Only non-zero values go on the wire (as a trailing
    /// byte), and only to peers 0.3+, so older peers never see it.
    pub purpose: u8,
}

/// Hello purpose: the second connection that carries pictures and files.
pub const PURPOSE_TRANSFER: u8 = 1;

/// What "power actions for all PCs" does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum PowerAction {
    Sleep = 1,
    Restart = 2,
    ShutDown = 3,
    /// Turn the screens off (the PC in use started its screensaver or turned its screen off),
    /// for peers announcing [`crate::caps::SCREEN_OFF`].
    ScreenOff = 4,
}

/// What a ClipOffer carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[repr(u8)]
pub enum ClipKind {
    /// One PNG (entry "image.png"), plus optional text copied with it.
    Image = 1,
    /// Files and folders, relative paths with '/' separators.
    Files = 2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipEntry {
    /// Relative path, '/'-separated. Folders are listed before their contents.
    pub path: String,
    pub size: u64,
    pub dir: bool,
}

/// Announces a transfer. The data of every non-folder entry follows in order as ClipChunk
/// frames, then ClipDone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipOffer {
    pub id: u64,
    pub kind: ClipKind,
    pub total: u64,
    pub text: String,
    pub entries: Vec<ClipEntry>,
}

/// Why a transfer stopped.
pub mod cancel_reason {
    /// The sender's clipboard changed again.
    pub const SUPERSEDED: u8 = 1;
    /// The receiver doesn't accept this kind or size.
    pub const REFUSED: u8 = 2;
    /// Reading or writing failed.
    pub const FAILED: u8 = 3;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairRequest {
    pub spake_msg: Vec<u8>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairResponse {
    /// 1 = host reply (carries SPAKE2 message), 2 = client confirmation.
    pub stage: u8,
    pub spake_msg: Vec<u8>,
    pub confirm: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Authenticate {
    pub session_id: u64,
    pub mac: [u8; 32],
}

/// Pressed-state snapshot: one bit per key slot ([`crate::keys::KeyCode::slot`]) and the
/// mouse buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateSnapshot {
    pub keys: [u8; KEY_BITSET_BYTES],
    pub buttons: u8,
}

impl Default for StateSnapshot {
    fn default() -> Self {
        Self {
            keys: [0; KEY_BITSET_BYTES],
            buttons: 0,
        }
    }
}

impl StateSnapshot {
    pub fn contains_slot(&self, slot: u16) -> bool {
        let s = slot as usize;
        s < keys::KEY_SLOTS && self.keys[s / 8] & (1 << (s % 8)) != 0
    }
    pub fn set_slot(&mut self, slot: u16) {
        let s = slot as usize;
        if s < keys::KEY_SLOTS {
            self.keys[s / 8] |= 1 << (s % 8);
        }
    }
    pub fn contains_button(&self, b: MouseButton) -> bool {
        self.buttons & b.bit() != 0
    }
    /// Slots set in this snapshot.
    pub fn slots(&self) -> impl Iterator<Item = u16> + '_ {
        (0..keys::KEY_SLOTS as u16).filter(|&s| self.contains_slot(s))
    }

    /// The same state as protocol 1 encodes it (Windows scan/VK slots).
    pub fn to_legacy(&self) -> LegacySnapshot {
        let mut out = LegacySnapshot {
            buttons: self.buttons,
            ..Default::default()
        };
        for slot in self.slots() {
            let win = keys::KeyCode::from_slot(slot).and_then(keys::windows::from_hid);
            if let Some(w) = win {
                out.set(keys::windows::legacy_slot(w));
            }
        }
        out
    }
}

/// Protocol 1 snapshot: 512 scan slots (`scan | extended << 8`), 256 VK slots, 5 buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegacySnapshot {
    pub scan_bits: [u8; 64],
    pub vk_bits: [u8; 32],
    pub buttons: u8,
}

impl Default for LegacySnapshot {
    fn default() -> Self {
        Self {
            scan_bits: [0; 64],
            vk_bits: [0; 32],
            buttons: 0,
        }
    }
}

impl LegacySnapshot {
    /// `slot` as returned by [`keys::windows::legacy_slot`].
    pub fn set(&mut self, slot: u16) {
        if slot >= 512 {
            let v = (slot - 512) as usize & 0xff;
            self.vk_bits[v / 8] |= 1 << (v % 8);
        } else {
            let s = slot as usize & 0x1ff;
            self.scan_bits[s / 8] |= 1 << (s % 8);
        }
    }

    /// Convert to a protocol 2 snapshot (keys that have no HID code are dropped).
    pub fn to_snapshot(&self) -> StateSnapshot {
        let mut out = StateSnapshot {
            buttons: self.buttons,
            ..Default::default()
        };
        for i in 0..512u16 {
            if self.scan_bits[i as usize / 8] & (1 << (i % 8)) != 0 {
                let w = keys::windows::from_legacy_slot(i);
                if let Some(slot) =
                    keys::windows::to_hid(w.vk, w.scan, w.extended).and_then(|c| c.slot())
                {
                    out.set_slot(slot);
                }
            }
        }
        for v in 0..256u16 {
            if self.vk_bits[v as usize / 8] & (1 << (v % 8)) != 0 {
                if let Some(slot) = keys::windows::to_hid(v, 0, false).and_then(|c| c.slot()) {
                    out.set_slot(slot);
                }
            }
        }
        out
    }
}

/// Operating system of a peer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
#[repr(u8)]
pub enum Os {
    #[default]
    Unknown = 0,
    Windows = 1,
    Macos = 2,
    Linux = 3,
}

impl Os {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Os::Windows,
            2 => Os::Macos,
            3 => Os::Linux,
            _ => Os::Unknown,
        }
    }
    /// The OS this build runs on.
    pub fn current() -> Self {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Macos
        } else if cfg!(target_os = "linux") {
            Os::Linux
        } else {
            Os::Unknown
        }
    }
}

/// Capability bits in [`PeerInfo`].
pub mod caps {
    /// Can capture this PC's keyboard and mouse to control others.
    pub const CAPTURE: u32 = 1;
    /// Can be controlled (inject input).
    pub const INJECT: u32 = 2;
    /// Shares text through the clipboard.
    pub const CLIPBOARD_TEXT: u32 = 4;
    /// Shares pictures and files.
    pub const CLIPBOARD_RICH: u32 = 8;
    /// Can match Caps/Num/Scroll lock state on request.
    pub const LOCK_SYNC: u32 = 16;
    /// Understands [`crate::Message::SwapRoles`] (reverse the connection in one click).
    pub const SWAP_ROLES: u32 = 32;
    /// Sends and understands [`crate::Message::DeviceStatus`].
    pub const DEVICE_STATUS: u32 = 64;
    /// Understands [`crate::Message::LockScreen`] (locking one PC locks the others).
    pub const LOCK_SCREEN: u32 = 128;
    /// Understands clipboard text with HTML formatting (ClipboardUpdate format 2).
    pub const RICH_TEXT: u32 = 256;
    /// Can play game controller input ([`crate::Message::Gamepad`]).
    pub const GAMEPAD: u32 = 512;
    /// Both PCs' keyboards and mice drive both: the client also captures and sends input to
    /// the host ([`crate::Message::Arrangement`]).
    pub const TWO_WAY: u32 = 1024;
    /// Understands [`crate::Message::KeepAwake`].
    pub const KEEP_AWAKE: u32 = 2048;
    /// Understands [`crate::Message::SettingSync`].
    pub const SETTINGS_SYNC: u32 = 4096;
    /// Understands [`crate::Message::PointerHere`].
    pub const POINTER_HERE: u32 = 8192;
    /// Understands [`crate::Message::FindPointer`].
    pub const FIND_POINTER: u32 = 16384;
    /// Understands [`crate::Message::Power`].
    pub const POWER: u32 = 32768;
    /// Understands [`crate::PowerAction::ScreenOff`].
    pub const SCREEN_OFF: u32 = 65536;
    /// Understands [`crate::Message::Notify`].
    pub const NOTIFY: u32 = 131072;
}

/// A game controller in XInput terms (what Xbox controllers report on every OS).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GamepadState {
    /// Controller slot 0-3.
    pub index: u8,
    /// XInput button bits (A = 0x1000, B = 0x2000, …, D-pad up = 0x0001).
    pub buttons: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
}

impl GamepadState {
    /// Nothing pressed, sticks centered.
    pub fn neutral(index: u8) -> Self {
        Self {
            index,
            ..Default::default()
        }
    }
}

/// Most network adapters listed in a [`DeviceStatus`].
pub const MAX_MACS: usize = 8;

/// Battery, Wi-Fi signal and network adapters of a PC.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceStatus {
    /// Battery level 0-100; `None` without a battery.
    pub battery: Option<u8>,
    /// Plugged in (with a battery).
    pub charging: bool,
    /// Wi-Fi signal quality 0-100; `None` when not on Wi-Fi (or unknown).
    pub wifi: Option<u8>,
    /// Hardware addresses of its network adapters (to wake it with Wake-on-LAN).
    pub macs: Vec<[u8; 6]>,
    /// Seconds since someone last used its keyboard or mouse (capped; `None` = unknown).
    pub idle_s: Option<u16>,
}

/// Sent once by each side after a protocol 2 handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerInfo {
    pub os: Os,
    pub caps: u32,
    /// Why a capability is missing, for display on the other PC (e.g. "Accessibility
    /// permission is off"). Empty when everything works.
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ClientStats {
    pub injected: u64,
    pub rejected_dup: u64,
    pub rejected_session: u64,
    pub inject_p50_us: u32,
    pub inject_p95_us: u32,
    pub inject_p99_us: u32,
    pub held_keys: u16,
    pub held_buttons: u8,
}

impl ClientStats {
    pub const ENCODED_LEN: usize = 8 * 3 + 4 * 3 + 2 + 1;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub dpi: u16,
    pub primary: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardUpdate {
    /// 1 = UTF-8 text. 2 = text with HTML formatting (peers announcing
    /// [`caps::RICH_TEXT`]): `u32` text length, the text, then the HTML.
    pub format: u8,
    pub data: Vec<u8>,
}

impl ClipboardUpdate {
    pub fn text(text: String) -> Self {
        Self {
            format: 1,
            data: text.into_bytes(),
        }
    }

    pub fn rich(text: &str, html: &str) -> Self {
        let mut data = Vec::with_capacity(4 + text.len() + html.len());
        data.extend_from_slice(&(text.len() as u32).to_le_bytes());
        data.extend_from_slice(text.as_bytes());
        data.extend_from_slice(html.as_bytes());
        Self { format: 2, data }
    }

    /// The text and, for format 2, the HTML.
    pub fn parts(&self) -> Option<(String, Option<String>)> {
        match self.format {
            1 => Some((String::from_utf8(self.data.clone()).ok()?, None)),
            2 => {
                let n = u32::from_le_bytes(self.data.get(..4)?.try_into().ok()?) as usize;
                let text = std::str::from_utf8(self.data.get(4..4usize.checked_add(n)?)?).ok()?;
                let html = std::str::from_utf8(self.data.get(4 + n..)?).ok()?;
                Some((text.to_string(), Some(html.to_string())))
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum DisconnectReason {
    Shutdown = 0,
    UserRequested = 1,
    Replaced = 2,
    Unpaired = 3,
    ProtocolError = 4,
    Timeout = 5,
}

impl DisconnectReason {
    fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Shutdown,
            1 => Self::UserRequested,
            2 => Self::Replaced,
            3 => Self::Unpaired,
            5 => Self::Timeout,
            _ => Self::ProtocolError,
        }
    }
}

/// Error codes carried in ERROR frames.
pub mod error_code {
    pub const UNSUPPORTED_VERSION: u16 = 1;
    pub const NOT_PAIRED: u16 = 2;
    pub const PAIRING_FAILED: u16 = 3;
    pub const AUTH_FAILED: u16 = 4;
    pub const PROTOCOL: u16 = 5;
    pub const PAIRING_NOT_ACTIVE: u16 = 6;
    pub const BUSY: u16 = 7;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorMsg {
    pub code: u16,
    pub message: String,
}

/// Every protocol message.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Hello(Hello),
    PairRequest(PairRequest),
    PairResponse(PairResponse),
    Authenticate(Authenticate),
    MouseMove(MouseMove),
    MouseButton(MouseButtonEvent),
    /// Protocol 2 wheel (with flags).
    MouseWheel(MouseWheel),
    /// Protocol 1 wheel (`continuous` is not sent).
    MouseWheelV1(MouseWheel),
    /// Protocol 2 key (HID code).
    Key(KeyEvent),
    /// Protocol 1 key (Windows codes).
    KeyV1(LegacyKey),
    /// Protocol 2 snapshot.
    StateSnapshot(StateSnapshot),
    /// Protocol 1 snapshot.
    StateSnapshotV1(LegacySnapshot),
    /// Protocol 2: lock keys the receiver should match ([`crate::keys::lock`] bits).
    LockState(u8),
    Heartbeat {
        t_us: u64,
    },
    HeartbeatAck {
        t_us: u64,
        stats: ClientStats,
    },
    /// Protocol 2: who the peer is and what it can do.
    PeerInfo(PeerInfo),
    ScreenTopology(Vec<MonitorInfo>),
    ClipboardUpdate(ClipboardUpdate),
    ReleaseAll,
    /// Swap host and client (see [`crate::MessageType::SwapRoles`]).
    SwapRoles,
    DeviceStatus(crate::DeviceStatus),
    /// Lock this PC's screen (see [`crate::MessageType::LockScreen`]).
    LockScreen,
    /// Someone is using the sender (see [`crate::MessageType::KeepAwake`]).
    KeepAwake,
    /// An option that works across PCs, by name, turned on or off on the sender.
    SettingSync {
        name: String,
        on: bool,
    },
    /// Host → client: the pointer is on this client now (true) or has left it (false).
    PointerHere(bool),
    /// Host → client: show where the pointer is.
    FindPointer,
    /// Sleep, restart or shut down along with the sender.
    Power(PowerAction),
    /// A notification shown on the sender (see [`crate::MessageType::Notify`]).
    Notify {
        /// The PC (or phone) it was shown on.
        from: String,
        app: String,
        title: String,
        body: String,
    },
    Gamepad(GamepadState),
    /// The host's screens, and where each of the client's screens is in the host's arrangement
    /// (x, y, width, height in the host's units, in the client's screen order).
    Arrangement {
        host: Vec<MonitorInfo>,
        yours: Vec<(i32, i32, i32, i32)>,
    },
    Disconnect(DisconnectReason),
    Error(ErrorMsg),
    ClipOffer(ClipOffer),
    ClipChunk {
        id: u64,
        data: Vec<u8>,
    },
    ClipDone {
        id: u64,
    },
    ClipCancel {
        id: u64,
        reason: u8,
    },
    /// Files available on request (see [`crate::MessageType::ClipAnnounce`]).
    ClipAnnounce(ClipOffer),
    ClipFetch {
        id: u64,
        index: u32,
    },
    ClipPart {
        id: u64,
        index: u32,
        data: Vec<u8>,
    },
    ClipPartEnd {
        id: u64,
        index: u32,
    },
    /// Sound: interleaved 16-bit little-endian samples.
    Audio {
        rate: u32,
        channels: u8,
        pcm: Vec<u8>,
    },
    /// "Send me your microphone" (true) or stop.
    MicControl(bool),
    /// The sender's microphone: interleaved 16-bit little-endian samples.
    MicAudio {
        rate: u32,
        channels: u8,
        pcm: Vec<u8>,
    },
    /// "Send me your camera" (true) or stop.
    CamControl(bool),
    /// One camera frame, JPEG.
    CamFrame {
        width: u16,
        height: u16,
        jpeg: Vec<u8>,
    },
}

impl From<InputEvent> for Message {
    fn from(e: InputEvent) -> Self {
        match e {
            InputEvent::Move(m) => Message::MouseMove(m),
            InputEvent::Button(b) => Message::MouseButton(b),
            InputEvent::Wheel(w) => Message::MouseWheel(w),
            InputEvent::Key(k) => Message::Key(k),
        }
    }
}

impl Message {
    pub fn msg_type(&self) -> MessageType {
        use MessageType as T;
        match self {
            Message::Hello(_) => T::Hello,
            Message::PairRequest(_) => T::PairRequest,
            Message::PairResponse(_) => T::PairResponse,
            Message::Authenticate(_) => T::Authenticate,
            Message::MouseMove(_) => T::InputMouseMove,
            Message::MouseButton(_) => T::InputMouseButton,
            Message::MouseWheel(_) => T::InputMouseWheelEx,
            Message::MouseWheelV1(_) => T::InputMouseWheel,
            Message::Key(_) => T::InputKeyHid,
            Message::KeyV1(_) => T::InputKey,
            Message::StateSnapshot(_) => T::InputStateSnapshotHid,
            Message::StateSnapshotV1(_) => T::InputStateSnapshot,
            Message::LockState(_) => T::LockState,
            Message::Heartbeat { .. } => T::Heartbeat,
            Message::HeartbeatAck { .. } => T::HeartbeatAck,
            Message::PeerInfo(_) => T::PeerInfo,
            Message::ScreenTopology(_) => T::ScreenTopology,
            Message::ClipboardUpdate(_) => T::ClipboardUpdate,
            Message::ReleaseAll => T::ReleaseAll,
            Message::SwapRoles => T::SwapRoles,
            Message::DeviceStatus(_) => T::DeviceStatus,
            Message::LockScreen => T::LockScreen,
            Message::KeepAwake => T::KeepAwake,
            Message::SettingSync { .. } => T::SettingSync,
            Message::PointerHere(_) => T::PointerHere,
            Message::FindPointer => T::FindPointer,
            Message::Power(_) => T::Power,
            Message::Notify { .. } => T::Notify,
            Message::Gamepad(_) => T::Gamepad,
            Message::Arrangement { .. } => T::Arrangement,
            Message::Disconnect(_) => T::Disconnect,
            Message::Error(_) => T::Error,
            Message::ClipOffer(_) => T::ClipOffer,
            Message::ClipChunk { .. } => T::ClipChunk,
            Message::ClipDone { .. } => T::ClipDone,
            Message::ClipCancel { .. } => T::ClipCancel,
            Message::ClipAnnounce(_) => T::ClipAnnounce,
            Message::ClipFetch { .. } => T::ClipFetch,
            Message::ClipPart { .. } => T::ClipPart,
            Message::ClipPartEnd { .. } => T::ClipPartEnd,
            Message::Audio { .. } => T::Audio,
            Message::MicControl(_) => T::MicControl,
            Message::MicAudio { .. } => T::MicAudio,
            Message::CamControl(_) => T::CamControl,
            Message::CamFrame { .. } => T::CamFrame,
        }
    }

    /// The input event carried by this message, if any. Protocol 1 keys are converted to
    /// HID codes (keys without one are dropped).
    pub fn as_input(&self) -> Option<InputEvent> {
        match self {
            Message::MouseMove(m) => Some(InputEvent::Move(*m)),
            Message::MouseButton(b) => Some(InputEvent::Button(*b)),
            Message::MouseWheel(w) => Some(InputEvent::Wheel(*w)),
            Message::MouseWheelV1(w) => Some(InputEvent::Wheel(MouseWheel {
                continuous: false,
                ..*w
            })),
            Message::Key(k) => Some(InputEvent::Key(*k)),
            Message::KeyV1(k) => k.to_key().map(InputEvent::Key),
            _ => None,
        }
    }

    /// This message as a peer speaking `protocol` understands it. Returns `None` for
    /// messages that protocol can't carry (they are skipped, never sent).
    pub fn for_protocol(self, protocol: u8) -> Option<Message> {
        if protocol >= crate::PROTOCOL_HID {
            return Some(match self {
                Message::KeyV1(k) => Message::Key(k.to_key()?),
                Message::StateSnapshotV1(s) => Message::StateSnapshot(s.to_snapshot()),
                Message::MouseWheelV1(w) => Message::MouseWheel(w),
                m => m,
            });
        }
        Some(match self {
            Message::Key(k) => Message::KeyV1(LegacyKey::from_key(&k)?),
            Message::StateSnapshot(s) => Message::StateSnapshotV1(s.to_legacy()),
            Message::MouseWheel(w) => Message::MouseWheelV1(w),
            Message::LockState(_)
            | Message::PeerInfo(_)
            | Message::SwapRoles
            | Message::DeviceStatus(_)
            | Message::LockScreen
            | Message::KeepAwake
            | Message::SettingSync { .. }
            | Message::PointerHere(_)
            | Message::FindPointer
            | Message::Power(_)
            | Message::Notify { .. }
            | Message::Gamepad(_)
            | Message::Arrangement { .. }
            | Message::Audio { .. }
            | Message::MicControl(_)
            | Message::MicAudio { .. }
            | Message::CamControl(_)
            | Message::CamFrame { .. } => return None,
            m => m,
        })
    }

    pub fn encode_payload(&self, w: &mut ByteWriter<'_>) {
        match self {
            Message::Hello(h) => {
                w.u8(h.min_version);
                w.u8(h.max_version);
                w.u8(h.role as u8);
                w.bytes(&h.machine_id);
                w.bytes(&h.nonce);
                w.str16(&h.name, MAX_NAME_BYTES);
                w.str16(&h.app_version, MAX_NAME_BYTES);
                if h.purpose != 0 {
                    w.u8(h.purpose);
                }
            }
            Message::PairRequest(p) => {
                w.bytes16(&p.spake_msg);
                w.str16(&p.name, MAX_NAME_BYTES);
            }
            Message::PairResponse(p) => {
                w.u8(p.stage);
                w.bytes16(&p.spake_msg);
                w.bytes(&p.confirm);
            }
            Message::Authenticate(a) => {
                w.u64(a.session_id);
                w.bytes(&a.mac);
            }
            Message::MouseMove(m) => {
                w.u8(m.mode as u8);
                w.i32(m.x);
                w.i32(m.y);
            }
            Message::MouseButton(b) => {
                w.u8(b.button as u8);
                w.u8(b.down as u8);
            }
            Message::MouseWheel(m) => {
                w.u8(m.axis as u8);
                w.i32(m.delta);
                w.u8(m.continuous as u8);
            }
            Message::MouseWheelV1(m) => {
                w.u8(m.axis as u8);
                w.i32(m.delta);
            }
            Message::Key(k) => {
                w.u16(k.code.page);
                w.u16(k.code.usage);
                w.u8((k.up as u8) | ((k.repeat as u8) << 1));
            }
            Message::KeyV1(k) => {
                w.u16(k.vk);
                w.u16(k.scan);
                w.u8((k.up as u8) | ((k.extended as u8) << 1));
            }
            Message::StateSnapshot(s) => {
                w.bytes(&s.keys);
                w.u8(s.buttons);
            }
            Message::StateSnapshotV1(s) => {
                w.bytes(&s.scan_bits);
                w.bytes(&s.vk_bits);
                w.u8(s.buttons);
            }
            Message::LockState(b) => w.u8(*b),
            Message::PeerInfo(p) => {
                w.u8(p.os as u8);
                w.u32(p.caps);
                w.str16(&p.detail, MAX_NAME_BYTES);
            }
            Message::Heartbeat { t_us } => w.u64(*t_us),
            Message::HeartbeatAck { t_us, stats } => {
                w.u64(*t_us);
                w.u64(stats.injected);
                w.u64(stats.rejected_dup);
                w.u64(stats.rejected_session);
                w.u32(stats.inject_p50_us);
                w.u32(stats.inject_p95_us);
                w.u32(stats.inject_p99_us);
                w.u16(stats.held_keys);
                w.u8(stats.held_buttons);
            }
            Message::ScreenTopology(mons) => {
                let n = mons.len().min(MAX_MONITORS);
                w.u8(n as u8);
                for m in &mons[..n] {
                    w.str16(&m.id, MAX_NAME_BYTES);
                    w.i32(m.x);
                    w.i32(m.y);
                    w.u32(m.width);
                    w.u32(m.height);
                    w.u16(m.dpi);
                    w.u8(m.primary as u8);
                }
            }
            Message::ClipboardUpdate(c) => {
                w.u8(c.format);
                let n = c.data.len().min(MAX_CLIPBOARD_BYTES);
                w.bytes32(&c.data[..n]);
            }
            Message::ReleaseAll
            | Message::SwapRoles
            | Message::LockScreen
            | Message::KeepAwake
            | Message::FindPointer => {}
            Message::SettingSync { name, on } => {
                w.str16(name, 64);
                w.u8(*on as u8);
            }
            Message::Notify {
                from,
                app,
                title,
                body,
            } => {
                w.str16(from, crate::MAX_NAME_BYTES);
                w.str16(app, crate::NOTIFY_APP_MAX as usize);
                w.str16(title, crate::NOTIFY_TITLE_MAX as usize);
                w.str16(body, crate::NOTIFY_BODY_MAX as usize);
            }
            Message::PointerHere(here) => w.u8(*here as u8),
            Message::Power(a) => w.u8(*a as u8),
            Message::MicControl(on) | Message::CamControl(on) => w.u8(*on as u8),
            Message::CamFrame {
                width,
                height,
                jpeg,
            } => {
                w.u16(*width);
                w.u16(*height);
                let n = jpeg.len().min(crate::MAX_CAM_FRAME_BYTES);
                w.bytes32(&jpeg[..n]);
            }
            Message::Audio {
                rate,
                channels,
                pcm,
            }
            | Message::MicAudio {
                rate,
                channels,
                pcm,
            } => {
                w.u32(*rate);
                w.u8(*channels);
                let n = pcm.len().min(crate::MAX_AUDIO_BYTES) & !1;
                w.bytes32(&pcm[..n]);
            }
            Message::Arrangement { host, yours } => {
                let n = host.len().min(MAX_MONITORS);
                w.u8(n as u8);
                for m in &host[..n] {
                    w.str16(&m.id, MAX_NAME_BYTES);
                    w.i32(m.x);
                    w.i32(m.y);
                    w.u32(m.width);
                    w.u32(m.height);
                    w.u16(m.dpi);
                    w.u8(m.primary as u8);
                }
                let k = yours.len().min(MAX_MONITORS);
                w.u8(k as u8);
                for r in &yours[..k] {
                    w.i32(r.0);
                    w.i32(r.1);
                    w.i32(r.2);
                    w.i32(r.3);
                }
            }
            Message::Gamepad(g) => {
                w.u8(g.index);
                w.u16(g.buttons);
                w.u8(g.left_trigger);
                w.u8(g.right_trigger);
                for v in [g.lx, g.ly, g.rx, g.ry] {
                    w.u16(v as u16);
                }
                w.u16(0); // reserved
            }
            Message::DeviceStatus(d) => {
                w.u8(d.battery.map_or(0xFF, |b| b.min(100)));
                w.u8(d.charging as u8);
                w.u8(d.wifi.map_or(0xFF, |q| q.min(100)));
                w.u16(d.idle_s.map_or(u16::MAX, |s| s.min(u16::MAX - 1)));
                let n = d.macs.len().min(crate::MAX_MACS);
                w.u8(n as u8);
                for m in &d.macs[..n] {
                    w.bytes(m);
                }
            }
            Message::Disconnect(r) => w.u8(*r as u8),
            Message::Error(e) => {
                w.u16(e.code);
                w.str16(&e.message, MAX_NAME_BYTES);
            }
            Message::ClipOffer(o) | Message::ClipAnnounce(o) => {
                w.u64(o.id);
                w.u8(o.kind as u8);
                w.u64(o.total);
                w.bytes32(o.text.as_bytes());
                w.u32(o.entries.len() as u32);
                for e in &o.entries {
                    w.u8(e.dir as u8);
                    w.u64(e.size);
                    w.str16(&e.path, MAX_CLIP_PATH_BYTES);
                }
            }
            Message::ClipChunk { id, data } => {
                w.u64(*id);
                w.bytes32(data);
            }
            Message::ClipDone { id } => w.u64(*id),
            Message::ClipCancel { id, reason } => {
                w.u64(*id);
                w.u8(*reason);
            }
            Message::ClipFetch { id, index } | Message::ClipPartEnd { id, index } => {
                w.u64(*id);
                w.u32(*index);
            }
            Message::ClipPart { id, index, data } => {
                w.u64(*id);
                w.u32(*index);
                w.bytes32(data);
            }
        }
    }

    pub fn decode(ty: MessageType, payload: &[u8]) -> Result<Message> {
        let mut r = ByteReader::new(payload);
        let msg = match ty {
            MessageType::Hello => Message::Hello(Hello {
                min_version: r.u8()?,
                max_version: r.u8()?,
                role: Role::from_u8(r.u8()?)?,
                machine_id: r.array()?,
                nonce: r.array()?,
                name: r.str16(MAX_NAME_BYTES)?,
                app_version: r.str16(MAX_NAME_BYTES)?,
                purpose: if r.remaining() > 0 { r.u8()? } else { 0 },
            }),
            MessageType::PairRequest => Message::PairRequest(PairRequest {
                spake_msg: r.bytes16(1024)?.to_vec(),
                name: r.str16(MAX_NAME_BYTES)?,
            }),
            MessageType::PairResponse => {
                let stage = r.u8()?;
                if stage != 1 && stage != 2 {
                    return Err(ProtocolError::InvalidField("pair stage"));
                }
                Message::PairResponse(PairResponse {
                    stage,
                    spake_msg: r.bytes16(1024)?.to_vec(),
                    confirm: r.array()?,
                })
            }
            MessageType::Authenticate => Message::Authenticate(Authenticate {
                session_id: r.u64()?,
                mac: r.array()?,
            }),
            MessageType::InputMouseMove => {
                let mode = match r.u8()? {
                    0 => MoveMode::Absolute,
                    1 => MoveMode::Relative,
                    _ => return Err(ProtocolError::InvalidField("move mode")),
                };
                Message::MouseMove(MouseMove {
                    mode,
                    x: r.i32()?,
                    y: r.i32()?,
                })
            }
            MessageType::InputMouseButton => {
                let button =
                    MouseButton::from_u8(r.u8()?).ok_or(ProtocolError::InvalidField("button"))?;
                let down = match r.u8()? {
                    0 => false,
                    1 => true,
                    _ => return Err(ProtocolError::InvalidField("button state")),
                };
                Message::MouseButton(MouseButtonEvent { button, down })
            }
            MessageType::InputMouseWheel | MessageType::InputMouseWheelEx => {
                let axis = match r.u8()? {
                    0 => WheelAxis::Vertical,
                    1 => WheelAxis::Horizontal,
                    _ => return Err(ProtocolError::InvalidField("wheel axis")),
                };
                let delta = r.i32()?;
                if ty == MessageType::InputMouseWheel {
                    Message::MouseWheelV1(MouseWheel {
                        axis,
                        delta,
                        continuous: false,
                    })
                } else {
                    let flags = r.u8()?;
                    if flags & !1 != 0 {
                        return Err(ProtocolError::InvalidField("wheel flags"));
                    }
                    Message::MouseWheel(MouseWheel {
                        axis,
                        delta,
                        continuous: flags & 1 != 0,
                    })
                }
            }
            MessageType::InputKeyHid => {
                let code = keys::KeyCode::new(r.u16()?, r.u16()?);
                let flags = r.u8()?;
                if flags & !0b11 != 0 {
                    return Err(ProtocolError::InvalidField("key flags"));
                }
                if code.slot().is_none() {
                    return Err(ProtocolError::InvalidField("key code"));
                }
                Message::Key(KeyEvent {
                    code,
                    up: flags & 1 != 0,
                    repeat: flags & 2 != 0,
                })
            }
            MessageType::InputStateSnapshotHid => {
                let keys = r.array()?;
                let buttons = r.u8()?;
                if buttons & !0x1f != 0 {
                    return Err(ProtocolError::InvalidField("button mask"));
                }
                Message::StateSnapshot(StateSnapshot { keys, buttons })
            }
            MessageType::LockState => {
                let b = r.u8()?;
                if b & !0b111 != 0 {
                    return Err(ProtocolError::InvalidField("lock state"));
                }
                Message::LockState(b)
            }
            MessageType::PeerInfo => Message::PeerInfo(PeerInfo {
                os: Os::from_u8(r.u8()?),
                caps: r.u32()?,
                detail: r.str16(MAX_NAME_BYTES)?,
            }),
            MessageType::InputKey => {
                let vk = r.u16()?;
                let scan = r.u16()?;
                let flags = r.u8()?;
                if flags & !0b11 != 0 {
                    return Err(ProtocolError::InvalidField("key flags"));
                }
                if vk > 0xff || scan > 0xff {
                    return Err(ProtocolError::InvalidField("key code"));
                }
                Message::KeyV1(LegacyKey {
                    vk,
                    scan,
                    up: flags & 1 != 0,
                    extended: flags & 2 != 0,
                })
            }
            MessageType::InputStateSnapshot => {
                let scan_bits = r.array()?;
                let vk_bits = r.array()?;
                let buttons = r.u8()?;
                if buttons & !0x1f != 0 {
                    return Err(ProtocolError::InvalidField("button mask"));
                }
                Message::StateSnapshotV1(LegacySnapshot {
                    scan_bits,
                    vk_bits,
                    buttons,
                })
            }
            MessageType::Heartbeat => Message::Heartbeat { t_us: r.u64()? },
            MessageType::HeartbeatAck => Message::HeartbeatAck {
                t_us: r.u64()?,
                stats: ClientStats {
                    injected: r.u64()?,
                    rejected_dup: r.u64()?,
                    rejected_session: r.u64()?,
                    inject_p50_us: r.u32()?,
                    inject_p95_us: r.u32()?,
                    inject_p99_us: r.u32()?,
                    held_keys: r.u16()?,
                    held_buttons: r.u8()?,
                },
            },
            MessageType::ScreenTopology => {
                let n = r.u8()? as usize;
                if n > MAX_MONITORS {
                    return Err(ProtocolError::InvalidField("too many monitors"));
                }
                let mut mons = Vec::with_capacity(n);
                for _ in 0..n {
                    let m = MonitorInfo {
                        id: r.str16(MAX_NAME_BYTES)?,
                        x: r.i32()?,
                        y: r.i32()?,
                        width: r.u32()?,
                        height: r.u32()?,
                        dpi: r.u16()?,
                        primary: r.u8()? != 0,
                    };
                    if m.width == 0 || m.height == 0 || m.width > 65_536 || m.height > 65_536 {
                        return Err(ProtocolError::InvalidField("monitor size"));
                    }
                    mons.push(m);
                }
                Message::ScreenTopology(mons)
            }
            MessageType::ClipboardUpdate => {
                let format = r.u8()?;
                if format != 1 && format != 2 {
                    return Err(ProtocolError::InvalidField("clipboard format"));
                }
                let data = r.bytes32(MAX_CLIPBOARD_BYTES)?;
                let c = ClipboardUpdate {
                    format,
                    data: data.to_vec(),
                };
                if c.parts().is_none() {
                    return Err(ProtocolError::InvalidUtf8);
                }
                Message::ClipboardUpdate(c)
            }
            MessageType::ReleaseAll => Message::ReleaseAll,
            MessageType::SwapRoles => Message::SwapRoles,
            MessageType::LockScreen => Message::LockScreen,
            MessageType::KeepAwake => Message::KeepAwake,
            MessageType::SettingSync => Message::SettingSync {
                name: r.str16(64)?,
                on: r.u8()? != 0,
            },
            MessageType::PointerHere => Message::PointerHere(r.u8()? != 0),
            MessageType::Notify => Message::Notify {
                from: r.str16(crate::MAX_NAME_BYTES)?,
                app: r.str16(crate::NOTIFY_APP_MAX as usize)?,
                title: r.str16(crate::NOTIFY_TITLE_MAX as usize)?,
                body: r.str16(crate::NOTIFY_BODY_MAX as usize)?,
            },
            MessageType::FindPointer => Message::FindPointer,
            MessageType::Power => Message::Power(match r.u8()? {
                1 => PowerAction::Sleep,
                2 => PowerAction::Restart,
                3 => PowerAction::ShutDown,
                4 => PowerAction::ScreenOff,
                _ => return Err(ProtocolError::InvalidField("power action")),
            }),
            MessageType::Audio | MessageType::MicAudio => {
                let rate = r.u32()?;
                let channels = r.u8()?;
                if !(8000..=192_000).contains(&rate) || channels == 0 || channels > 8 {
                    return Err(ProtocolError::InvalidField("audio format"));
                }
                let pcm = r.bytes32(crate::MAX_AUDIO_BYTES)?.to_vec();
                if ty == MessageType::Audio {
                    Message::Audio {
                        rate,
                        channels,
                        pcm,
                    }
                } else {
                    Message::MicAudio {
                        rate,
                        channels,
                        pcm,
                    }
                }
            }
            MessageType::MicControl => Message::MicControl(r.u8()? != 0),
            MessageType::CamControl => Message::CamControl(r.u8()? != 0),
            MessageType::CamFrame => Message::CamFrame {
                width: r.u16()?,
                height: r.u16()?,
                jpeg: r.bytes32(crate::MAX_CAM_FRAME_BYTES)?.to_vec(),
            },
            MessageType::Arrangement => {
                let n = r.u8()? as usize;
                if n > MAX_MONITORS {
                    return Err(ProtocolError::InvalidField("too many monitors"));
                }
                let mut host = Vec::with_capacity(n);
                for _ in 0..n {
                    host.push(MonitorInfo {
                        id: r.str16(MAX_NAME_BYTES)?,
                        x: r.i32()?,
                        y: r.i32()?,
                        width: r.u32()?,
                        height: r.u32()?,
                        dpi: r.u16()?,
                        primary: r.u8()? != 0,
                    });
                }
                let k = r.u8()? as usize;
                if k > MAX_MONITORS {
                    return Err(ProtocolError::InvalidField("too many monitors"));
                }
                let mut yours = Vec::with_capacity(k);
                for _ in 0..k {
                    let rect = (r.i32()?, r.i32()?, r.i32()?, r.i32()?);
                    if rect.2 <= 0 || rect.3 <= 0 {
                        return Err(ProtocolError::InvalidField("screen size"));
                    }
                    yours.push(rect);
                }
                Message::Arrangement { host, yours }
            }
            MessageType::Gamepad => {
                let index = r.u8()?;
                if index > 3 {
                    return Err(ProtocolError::InvalidField("gamepad index"));
                }
                let g = GamepadState {
                    index,
                    buttons: r.u16()?,
                    left_trigger: r.u8()?,
                    right_trigger: r.u8()?,
                    lx: r.u16()? as i16,
                    ly: r.u16()? as i16,
                    rx: r.u16()? as i16,
                    ry: r.u16()? as i16,
                };
                let _reserved = r.u16()?;
                Message::Gamepad(g)
            }
            MessageType::DeviceStatus => {
                let pct = |v: u8| -> Result<Option<u8>> {
                    match v {
                        0xFF => Ok(None),
                        0..=100 => Ok(Some(v)),
                        _ => Err(ProtocolError::InvalidField("percentage")),
                    }
                };
                let battery = pct(r.u8()?)?;
                let charging = r.u8()? != 0;
                let wifi = pct(r.u8()?)?;
                let idle_s = match r.u16()? {
                    u16::MAX => None,
                    s => Some(s),
                };
                let n = r.u8()? as usize;
                if n > crate::MAX_MACS {
                    return Err(ProtocolError::InvalidField("too many adapters"));
                }
                let mut macs = Vec::with_capacity(n);
                for _ in 0..n {
                    macs.push(r.array::<6>()?);
                }
                Message::DeviceStatus(crate::DeviceStatus {
                    battery,
                    charging,
                    wifi,
                    macs,
                    idle_s,
                })
            }
            MessageType::Disconnect => Message::Disconnect(DisconnectReason::from_u8(r.u8()?)),
            MessageType::Error => Message::Error(ErrorMsg {
                code: r.u16()?,
                message: r.str16(MAX_NAME_BYTES)?,
            }),
            MessageType::ClipOffer | MessageType::ClipAnnounce => {
                let id = r.u64()?;
                let kind = match r.u8()? {
                    1 => ClipKind::Image,
                    2 => ClipKind::Files,
                    _ => return Err(ProtocolError::InvalidField("clip kind")),
                };
                let total = r.u64()?;
                let text = std::str::from_utf8(r.bytes32(MAX_CLIPBOARD_BYTES)?)
                    .map_err(|_| ProtocolError::InvalidUtf8)?
                    .to_owned();
                let n = r.u32()? as usize;
                if n > MAX_CLIP_ENTRIES {
                    return Err(ProtocolError::InvalidField("too many clip entries"));
                }
                let mut entries = Vec::with_capacity(n.min(1024));
                for _ in 0..n {
                    let dir = match r.u8()? {
                        0 => false,
                        1 => true,
                        _ => return Err(ProtocolError::InvalidField("clip entry dir")),
                    };
                    let size = r.u64()?;
                    let path = r.str16(MAX_CLIP_PATH_BYTES)?;
                    entries.push(ClipEntry { path, size, dir });
                }
                let offer = ClipOffer {
                    id,
                    kind,
                    total,
                    text,
                    entries,
                };
                if ty == MessageType::ClipAnnounce {
                    Message::ClipAnnounce(offer)
                } else {
                    Message::ClipOffer(offer)
                }
            }
            MessageType::ClipFetch => Message::ClipFetch {
                id: r.u64()?,
                index: r.u32()?,
            },
            MessageType::ClipPartEnd => Message::ClipPartEnd {
                id: r.u64()?,
                index: r.u32()?,
            },
            MessageType::ClipPart => Message::ClipPart {
                id: r.u64()?,
                index: r.u32()?,
                data: r.bytes32(MAX_CHUNK_BYTES)?.to_vec(),
            },
            MessageType::ClipChunk => Message::ClipChunk {
                id: r.u64()?,
                data: r.bytes32(MAX_CHUNK_BYTES)?.to_vec(),
            },
            MessageType::ClipDone => Message::ClipDone { id: r.u64()? },
            MessageType::ClipCancel => Message::ClipCancel {
                id: r.u64()?,
                reason: r.u8()?,
            },
        };
        r.finish()?;
        Ok(msg)
    }
}
