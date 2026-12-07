//! FlowKVM wire protocol.
//!
//! The frame format (24-byte header) is version 1 and unchanged since 0.1. On top of it, the
//! session protocol is negotiated in HELLO (`min_version`..`max_version`): protocol 1 carries
//! Windows key codes (0.1 to 0.3), protocol 2 carries USB HID key codes, lock-key state, scroll
//! flags and peer capabilities (0.4+). Messages added in protocol 2 are only ever sent to peers
//! that negotiated it.
//!
//! Pure encoding/decoding: no I/O, no allocation on the input hot path beyond the
//! caller-supplied output buffer. See `docs/PROTOCOL.md` for the normative description.

mod codec;
mod input;
pub mod keys;
mod messages;

pub use codec::{ByteReader, ByteWriter};
pub use input::*;
pub use keys::KeyCode;
pub use messages::*;

use thiserror::Error;

/// Frame format version written in every header (unchanged since 0.1).
pub const FRAME_VERSION: u8 = 1;
/// Highest session protocol version this build speaks (negotiated in HELLO).
pub const PROTOCOL_VERSION: u8 = 2;
/// Lowest session protocol version this build can speak.
pub const MIN_PROTOCOL_VERSION: u8 = 1;
/// First session protocol with HID key codes, lock state, scroll flags and peer info.
pub const PROTOCOL_HID: u8 = 2;
/// Size of the fixed frame header.
pub const HEADER_LEN: usize = 24;
/// Global hard limit for any payload.
pub const MAX_PAYLOAD: u32 = 1 << 20;
/// Hard limit for clipboard text (payload minus its own framing).
pub const MAX_CLIPBOARD_BYTES: usize = MAX_PAYLOAD as usize - 16;
/// Maximum number of monitors in one topology message.
pub const MAX_MONITORS: usize = 32;
/// Maximum length of names / short strings.
pub const MAX_NAME_BYTES: usize = 256;
/// Longest app name, title and text of a [`MessageType::Notify`] (bytes; longer is cut).
pub const NOTIFY_APP_MAX: u32 = 64;
pub const NOTIFY_TITLE_MAX: u32 = 256;
pub const NOTIFY_BODY_MAX: u32 = 1024;
/// Largest data block in one ClipChunk frame.
pub const MAX_CHUNK_BYTES: usize = 256 * 1024;
/// Most entries (files + folders) one ClipOffer may list.
pub const MAX_CLIP_ENTRIES: usize = 20_000;
/// Longest relative path in a ClipOffer entry.
pub const MAX_CLIP_PATH_BYTES: usize = 1024;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    #[error("unsupported protocol version {0}")]
    UnsupportedVersion(u8),
    #[error("unknown message type 0x{0:02x}")]
    UnknownType(u8),
    #[error("reserved flags set: 0x{0:04x}")]
    ReservedFlags(u16),
    #[error("payload too large for {ty:?}: {len} bytes (max {max})")]
    PayloadTooLarge { ty: MessageType, len: u32, max: u32 },
    #[error("invalid payload length for {ty:?}: {len} bytes (expected {expected})")]
    BadLength {
        ty: MessageType,
        len: u32,
        expected: u32,
    },
    #[error("truncated payload")]
    Truncated,
    #[error("trailing bytes after payload")]
    TrailingBytes,
    #[error("invalid field value: {0}")]
    InvalidField(&'static str),
    #[error("string is not valid UTF-8")]
    InvalidUtf8,
}

pub type Result<T, E = ProtocolError> = std::result::Result<T, E>;

/// Wire message type identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum MessageType {
    Hello = 0x01,
    PairRequest = 0x02,
    PairResponse = 0x03,
    Authenticate = 0x04,
    InputMouseMove = 0x10,
    InputMouseButton = 0x11,
    InputMouseWheel = 0x12,
    /// Protocol 1: Windows virtual key + scan code.
    InputKey = 0x13,
    /// Protocol 1: Windows scan/VK bitsets.
    InputStateSnapshot = 0x14,
    /// Protocol 2: HID key code.
    InputKeyHid = 0x15,
    /// Protocol 2: HID key slot bitset.
    InputStateSnapshotHid = 0x16,
    /// Protocol 2: wheel with flags (continuous).
    InputMouseWheelEx = 0x17,
    /// Protocol 2: Caps/Num/Scroll lock state the receiver should match.
    LockState = 0x18,
    Heartbeat = 0x20,
    HeartbeatAck = 0x21,
    /// Protocol 2: operating system and capabilities, sent once after the handshake.
    PeerInfo = 0x22,
    /// Swap host and client: the receiver takes the other role and the two reconnect.
    /// Only sent to peers that announce [`crate::caps::SWAP_ROLES`].
    SwapRoles = 0x23,
    /// Battery, Wi-Fi signal and network adapters of the sender (peers announcing
    /// [`crate::caps::DEVICE_STATUS`]); sent now and then.
    DeviceStatus = 0x24,
    /// The sender's screen was locked: lock this one too (peers announcing
    /// [`crate::caps::LOCK_SCREEN`]).
    LockScreen = 0x25,
    /// A game controller's state (peers announcing [`crate::caps::GAMEPAD`]).
    Gamepad = 0x26,
    /// Host → client (peers announcing [`crate::caps::TWO_WAY`]): the host's screens and
    /// where the client's screens are arranged, so the client can send its own input over.
    Arrangement = 0x27,
    /// Someone is using the sender: turn the screen on and stay awake (peers announcing
    /// [`crate::caps::KEEP_AWAKE`]).
    KeepAwake = 0x28,
    /// An option that works across PCs was changed on the sender: match it (peers announcing
    /// [`crate::caps::SETTINGS_SYNC`]).
    SettingSync = 0x29,
    /// Host → client: whether the pointer is on this client now (peers announcing
    /// [`crate::caps::POINTER_HERE`]).
    PointerHere = 0x2A,
    /// Host → client: show where the pointer is (Ctrl tapped or mouse shaken on the host;
    /// peers announcing [`crate::caps::FIND_POINTER`]).
    FindPointer = 0x2B,
    /// Sleep (1), restart (2) or shut down (3) with the sender: "power actions for all PCs"
    /// (peers announcing [`crate::caps::POWER`]).
    Power = 0x2C,
    /// A notification shown on the sender, for the PC that has the pointer to show (peers
    /// announcing [`crate::caps::NOTIFY`]).
    Notify = 0x2D,
    ScreenTopology = 0x30,
    ClipboardUpdate = 0x31,
    ReleaseAll = 0x40,
    Disconnect = 0x41,
    Error = 0x42,
    /// Transfer connection only (peers 0.3+): announce a picture or files.
    ClipOffer = 0x50,
    ClipChunk = 0x51,
    ClipDone = 0x52,
    ClipCancel = 0x53,
    /// Transfer connection, peers 0.6+: the same as ClipOffer, but no data follows: the
    /// receiver asks for each file when it is pasted (ClipFetch).
    ClipAnnounce = 0x54,
    /// Receiver → sender: send entry `index` of an announced transfer (or every file, as a
    /// ClipOffer/ClipChunk/ClipDone transfer, when `index` is [`FETCH_ALL`]).
    ClipFetch = 0x55,
    /// Sender → receiver: data of one fetched entry.
    ClipPart = 0x56,
    /// Sender → receiver: the fetched entry is complete.
    ClipPartEnd = 0x57,
    /// Transfer connection, peers 0.7+: sound from the sender, as 16-bit PCM.
    Audio = 0x58,
    /// Transfer connection, peers 0.9.3+: "send me your microphone" (1) or stop (0).
    MicControl = 0x59,
    /// Transfer connection, peers 0.9.3+: the sender's microphone, as 16-bit PCM.
    MicAudio = 0x5A,
    /// Transfer connection, peers 0.9.3+: "send me your camera" (1) or stop (0).
    CamControl = 0x5B,
    /// Transfer connection, peers 0.9.3+: one camera frame, as JPEG.
    CamFrame = 0x5C,
}

/// Most PCM bytes in one Audio message (about 50 ms of 48 kHz stereo).
pub const MAX_AUDIO_BYTES: usize = 16 * 1024;
/// Largest camera frame (one JPEG).
pub const MAX_CAM_FRAME_BYTES: usize = MAX_PAYLOAD as usize - 16;

/// ClipFetch index that asks for the whole transfer at once.
pub const FETCH_ALL: u32 = u32::MAX;

/// Exact or maximum payload size rule for a message type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LengthRule {
    Exact(u32),
    Max(u32),
}

impl MessageType {
    pub const ALL: [MessageType; 45] = [
        MessageType::Hello,
        MessageType::PairRequest,
        MessageType::PairResponse,
        MessageType::Authenticate,
        MessageType::InputMouseMove,
        MessageType::InputMouseButton,
        MessageType::InputMouseWheel,
        MessageType::InputKey,
        MessageType::InputStateSnapshot,
        MessageType::InputKeyHid,
        MessageType::InputStateSnapshotHid,
        MessageType::InputMouseWheelEx,
        MessageType::LockState,
        MessageType::Heartbeat,
        MessageType::HeartbeatAck,
        MessageType::PeerInfo,
        MessageType::SwapRoles,
        MessageType::DeviceStatus,
        MessageType::LockScreen,
        MessageType::Gamepad,
        MessageType::Arrangement,
        MessageType::KeepAwake,
        MessageType::SettingSync,
        MessageType::PointerHere,
        MessageType::FindPointer,
        MessageType::Power,
        MessageType::Notify,
        MessageType::ScreenTopology,
        MessageType::ClipboardUpdate,
        MessageType::ReleaseAll,
        MessageType::Disconnect,
        MessageType::Error,
        MessageType::ClipOffer,
        MessageType::ClipChunk,
        MessageType::ClipDone,
        MessageType::ClipCancel,
        MessageType::ClipAnnounce,
        MessageType::ClipFetch,
        MessageType::ClipPart,
        MessageType::ClipPartEnd,
        MessageType::Audio,
        MessageType::MicControl,
        MessageType::MicAudio,
        MessageType::CamControl,
        MessageType::CamFrame,
    ];

    pub fn from_u8(v: u8) -> Result<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|t| *t as u8 == v)
            .ok_or(ProtocolError::UnknownType(v))
    }

    /// Size rule enforced on the header before any payload is read.
    pub fn length_rule(self) -> LengthRule {
        use MessageType::*;
        match self {
            Hello => LengthRule::Max(2 + 1 + 16 + 32 + 2 * (2 + MAX_NAME_BYTES as u32) + 1),
            PairRequest => LengthRule::Max(2 + 1024 + 2 + MAX_NAME_BYTES as u32),
            PairResponse => LengthRule::Max(1 + 2 + 1024 + 32),
            Authenticate => LengthRule::Exact(8 + 32),
            InputMouseMove => LengthRule::Exact(9),
            InputMouseButton => LengthRule::Exact(2),
            InputMouseWheel => LengthRule::Exact(5),
            InputKey => LengthRule::Exact(5),
            InputStateSnapshot => LengthRule::Exact(64 + 32 + 1),
            InputKeyHid => LengthRule::Exact(5),
            InputStateSnapshotHid => LengthRule::Exact(keys::KEY_BITSET_BYTES as u32 + 1),
            InputMouseWheelEx => LengthRule::Exact(6),
            LockState => LengthRule::Exact(1),
            PeerInfo => LengthRule::Max(1 + 4 + 2 + MAX_NAME_BYTES as u32),
            SwapRoles => LengthRule::Exact(0),
            DeviceStatus => LengthRule::Max(6 + 6 * crate::MAX_MACS as u32),
            LockScreen => LengthRule::Exact(0),
            KeepAwake => LengthRule::Exact(0),
            SettingSync => LengthRule::Max(2 + 64 + 1),
            PointerHere => LengthRule::Exact(1),
            FindPointer => LengthRule::Exact(0),
            Power => LengthRule::Exact(1),
            Notify => LengthRule::Max(
                4 * 2
                    + MAX_NAME_BYTES as u32
                    + crate::NOTIFY_APP_MAX
                    + crate::NOTIFY_TITLE_MAX
                    + crate::NOTIFY_BODY_MAX,
            ),
            Gamepad => LengthRule::Exact(15),
            Arrangement => {
                LengthRule::Max(2 + MAX_MONITORS as u32 * (2 + MAX_NAME_BYTES as u32 + 19 + 16))
            }
            Heartbeat => LengthRule::Exact(8),
            HeartbeatAck => LengthRule::Exact(8 + ClientStats::ENCODED_LEN as u32),
            ScreenTopology => {
                LengthRule::Max(1 + MAX_MONITORS as u32 * (2 + MAX_NAME_BYTES as u32 + 19))
            }
            ClipboardUpdate => LengthRule::Max(MAX_PAYLOAD),
            ReleaseAll => LengthRule::Exact(0),
            Disconnect => LengthRule::Exact(1),
            Error => LengthRule::Max(2 + 2 + MAX_NAME_BYTES as u32),
            ClipOffer | ClipAnnounce | ClipChunk | ClipPart => LengthRule::Max(MAX_PAYLOAD),
            ClipFetch | ClipPartEnd => LengthRule::Exact(12),
            ClipDone => LengthRule::Exact(8),
            Audio | MicAudio => LengthRule::Max(4 + 1 + 4 + MAX_AUDIO_BYTES as u32),
            MicControl | CamControl => LengthRule::Exact(1),
            CamFrame => LengthRule::Max(2 + 2 + 4 + MAX_CAM_FRAME_BYTES as u32),
            ClipCancel => LengthRule::Exact(9),
        }
    }

    /// True for message types that carry input and must only appear inside an authenticated session.
    pub fn is_input(self) -> bool {
        matches!(
            self,
            MessageType::InputMouseMove
                | MessageType::InputMouseButton
                | MessageType::InputMouseWheel
                | MessageType::InputKey
                | MessageType::InputStateSnapshot
                | MessageType::InputKeyHid
                | MessageType::InputStateSnapshotHid
                | MessageType::InputMouseWheelEx
                | MessageType::LockState
                | MessageType::ReleaseAll
        )
    }

    /// True for handshake messages (valid only with session id 0).
    pub fn is_handshake(self) -> bool {
        matches!(
            self,
            MessageType::Hello
                | MessageType::PairRequest
                | MessageType::PairResponse
                | MessageType::Authenticate
        )
    }
}

/// Fixed 24-byte frame header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub version: u8,
    pub msg_type: MessageType,
    pub flags: u16,
    pub payload_len: u32,
    pub session_id: u64,
    pub seq: u64,
}

impl Header {
    pub fn encode(&self, out: &mut [u8; HEADER_LEN]) {
        out[0] = self.version;
        out[1] = self.msg_type as u8;
        out[2..4].copy_from_slice(&self.flags.to_le_bytes());
        out[4..8].copy_from_slice(&self.payload_len.to_le_bytes());
        out[8..16].copy_from_slice(&self.session_id.to_le_bytes());
        out[16..24].copy_from_slice(&self.seq.to_le_bytes());
    }

    /// Decode and validate a header. Rejects bad versions, reserved flags, unknown types and
    /// payload lengths that violate the type's size rule, so a caller can safely allocate
    /// `payload_len` bytes afterwards.
    pub fn decode(b: &[u8; HEADER_LEN]) -> Result<Self> {
        let version = b[0];
        if version != FRAME_VERSION {
            return Err(ProtocolError::UnsupportedVersion(version));
        }
        let msg_type = MessageType::from_u8(b[1])?;
        let flags = u16::from_le_bytes([b[2], b[3]]);
        if flags != 0 {
            return Err(ProtocolError::ReservedFlags(flags));
        }
        let payload_len = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        if payload_len > MAX_PAYLOAD {
            return Err(ProtocolError::PayloadTooLarge {
                ty: msg_type,
                len: payload_len,
                max: MAX_PAYLOAD,
            });
        }
        match msg_type.length_rule() {
            LengthRule::Exact(n) if payload_len != n => {
                return Err(ProtocolError::BadLength {
                    ty: msg_type,
                    len: payload_len,
                    expected: n,
                })
            }
            LengthRule::Max(n) if payload_len > n => {
                return Err(ProtocolError::PayloadTooLarge {
                    ty: msg_type,
                    len: payload_len,
                    max: n,
                })
            }
            _ => {}
        }
        let session_id = u64::from_le_bytes(b[8..16].try_into().unwrap());
        let seq = u64::from_le_bytes(b[16..24].try_into().unwrap());
        Ok(Header {
            version,
            msg_type,
            flags,
            payload_len,
            session_id,
            seq,
        })
    }
}

/// A decoded frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub session_id: u64,
    pub seq: u64,
    pub message: Message,
}

/// Append a complete frame (header + payload) to `out`.
pub fn encode_frame(session_id: u64, seq: u64, message: &Message, out: &mut Vec<u8>) {
    let start = out.len();
    out.extend_from_slice(&[0u8; HEADER_LEN]);
    let mut w = ByteWriter::new(out);
    message.encode_payload(&mut w);
    let payload_len = (out.len() - start - HEADER_LEN) as u32;
    let header = Header {
        version: FRAME_VERSION,
        msg_type: message.msg_type(),
        flags: 0,
        payload_len,
        session_id,
        seq,
    };
    let mut hb = [0u8; HEADER_LEN];
    header.encode(&mut hb);
    out[start..start + HEADER_LEN].copy_from_slice(&hb);
}

/// Decode a frame from a validated header and its payload bytes.
pub fn decode_frame(header: &Header, payload: &[u8]) -> Result<Frame> {
    if payload.len() != header.payload_len as usize {
        return Err(ProtocolError::Truncated);
    }
    let message = Message::decode(header.msg_type, payload)?;
    Ok(Frame {
        session_id: header.session_id,
        seq: header.seq,
        message,
    })
}

/// Decode one frame from the front of `buf`. Returns the frame and number of bytes consumed,
/// or `Ok(None)` if more bytes are needed.
pub fn decode_from_slice(buf: &[u8]) -> Result<Option<(Frame, usize)>> {
    if buf.len() < HEADER_LEN {
        return Ok(None);
    }
    let header = Header::decode(buf[..HEADER_LEN].try_into().unwrap())?;
    let total = HEADER_LEN + header.payload_len as usize;
    if buf.len() < total {
        return Ok(None);
    }
    let frame = decode_frame(&header, &buf[HEADER_LEN..total])?;
    Ok(Some((frame, total)))
}
