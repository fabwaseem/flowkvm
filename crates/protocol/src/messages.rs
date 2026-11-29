use crate::codec::{ByteReader, ByteWriter};
use crate::input::*;
use crate::{
    MessageType, ProtocolError, Result, MAX_CLIPBOARD_BYTES, MAX_MONITORS, MAX_NAME_BYTES,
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

/// Pressed-state snapshot: 512 scan slots, 256 VK slots, 5 buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateSnapshot {
    pub scan_bits: [u8; 64],
    pub vk_bits: [u8; 32],
    pub buttons: u8,
}

impl Default for StateSnapshot {
    fn default() -> Self {
        Self {
            scan_bits: [0; 64],
            vk_bits: [0; 32],
            buttons: 0,
        }
    }
}

impl StateSnapshot {
    pub fn contains_slot(&self, slot: KeySlot) -> bool {
        match slot {
            KeySlot::Scan(s) => {
                let s = s as usize & 0x1ff;
                self.scan_bits[s / 8] & (1 << (s % 8)) != 0
            }
            KeySlot::Vk(v) => self.vk_bits[v as usize / 8] & (1 << (v % 8)) != 0,
        }
    }
    pub fn set_slot(&mut self, slot: KeySlot) {
        match slot {
            KeySlot::Scan(s) => {
                let s = s as usize & 0x1ff;
                self.scan_bits[s / 8] |= 1 << (s % 8)
            }
            KeySlot::Vk(v) => self.vk_bits[v as usize / 8] |= 1 << (v % 8),
        }
    }
    pub fn contains_button(&self, b: MouseButton) -> bool {
        self.buttons & b.bit() != 0
    }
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
    /// 1 = UTF-8 text.
    pub format: u8,
    pub data: Vec<u8>,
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
    MouseWheel(MouseWheel),
    Key(KeyEvent),
    StateSnapshot(StateSnapshot),
    Heartbeat { t_us: u64 },
    HeartbeatAck { t_us: u64, stats: ClientStats },
    ScreenTopology(Vec<MonitorInfo>),
    ClipboardUpdate(ClipboardUpdate),
    ReleaseAll,
    Disconnect(DisconnectReason),
    Error(ErrorMsg),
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
            Message::MouseWheel(_) => T::InputMouseWheel,
            Message::Key(_) => T::InputKey,
            Message::StateSnapshot(_) => T::InputStateSnapshot,
            Message::Heartbeat { .. } => T::Heartbeat,
            Message::HeartbeatAck { .. } => T::HeartbeatAck,
            Message::ScreenTopology(_) => T::ScreenTopology,
            Message::ClipboardUpdate(_) => T::ClipboardUpdate,
            Message::ReleaseAll => T::ReleaseAll,
            Message::Disconnect(_) => T::Disconnect,
            Message::Error(_) => T::Error,
        }
    }

    /// The input event carried by this message, if any.
    pub fn as_input(&self) -> Option<InputEvent> {
        match self {
            Message::MouseMove(m) => Some(InputEvent::Move(*m)),
            Message::MouseButton(b) => Some(InputEvent::Button(*b)),
            Message::MouseWheel(w) => Some(InputEvent::Wheel(*w)),
            Message::Key(k) => Some(InputEvent::Key(*k)),
            _ => None,
        }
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
            }
            Message::Key(k) => {
                w.u16(k.vk);
                w.u16(k.scan);
                w.u8((k.up as u8) | ((k.extended as u8) << 1));
            }
            Message::StateSnapshot(s) => {
                w.bytes(&s.scan_bits);
                w.bytes(&s.vk_bits);
                w.u8(s.buttons);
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
            Message::ReleaseAll => {}
            Message::Disconnect(r) => w.u8(*r as u8),
            Message::Error(e) => {
                w.u16(e.code);
                w.str16(&e.message, MAX_NAME_BYTES);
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
            MessageType::InputMouseWheel => {
                let axis = match r.u8()? {
                    0 => WheelAxis::Vertical,
                    1 => WheelAxis::Horizontal,
                    _ => return Err(ProtocolError::InvalidField("wheel axis")),
                };
                Message::MouseWheel(MouseWheel {
                    axis,
                    delta: r.i32()?,
                })
            }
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
                Message::Key(KeyEvent {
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
                Message::StateSnapshot(StateSnapshot {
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
                if format != 1 {
                    return Err(ProtocolError::InvalidField("clipboard format"));
                }
                let data = r.bytes32(MAX_CLIPBOARD_BYTES)?;
                if std::str::from_utf8(data).is_err() {
                    return Err(ProtocolError::InvalidUtf8);
                }
                Message::ClipboardUpdate(ClipboardUpdate {
                    format,
                    data: data.to_vec(),
                })
            }
            MessageType::ReleaseAll => Message::ReleaseAll,
            MessageType::Disconnect => Message::Disconnect(DisconnectReason::from_u8(r.u8()?)),
            MessageType::Error => Message::Error(ErrorMsg {
                code: r.u16()?,
                message: r.str16(MAX_NAME_BYTES)?,
            }),
        };
        r.finish()?;
        Ok(msg)
    }
}
