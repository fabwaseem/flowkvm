//! Connection handshake: HELLO exchange, optional SPAKE2 pairing, mutual authentication.
//! See docs/PROTOCOL.md §Handshake.

use crate::store::{Peer, Store};
use flowkvm_networking::framed::{FrameReader, FrameWriter};
use flowkvm_networking::NetError;
use flowkvm_protocol::{
    error_code, Authenticate, ErrorMsg, Hello, Message, PairRequest, PairResponse, Role,
    MIN_PROTOCOL_VERSION, PROTOCOL_VERSION,
};
use flowkvm_security::{
    auth_mac, random_bytes, random_session_id, verify_auth_mac, AuthRole, AuthTranscript,
    Fingerprint, PairingClient, PairingHostPending,
};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, thiserror::Error)]
pub enum HandshakeError {
    #[error("this device is not paired with the peer")]
    NotPaired,
    #[error("the host is not in pairing mode")]
    PairingNotActive,
    #[error("pairing failed (wrong code or tampered connection)")]
    PairingFailed,
    #[error("authentication failed")]
    AuthFailed,
    #[error("incompatible protocol version (peer supports {0}..={1})")]
    Version(u8, u8),
    #[error("unexpected message during handshake: {0}")]
    Unexpected(String),
    #[error("peer has the wrong role")]
    WrongRole,
    #[error("peer reported error {code}: {message}")]
    Remote { code: u16, message: String },
    #[error("network: {0}")]
    Net(#[from] NetError),
    #[error("storage: {0}")]
    Store(String),
    #[error("handshake timed out")]
    Timeout,
}

/// One-time pairing code window on the host.
#[derive(Clone)]
pub struct PairingWindow {
    pub normalized: String,
    pub display: String,
    pub expires: Instant,
    /// One-click invites: only this client certificate may pair.
    pub expect_peer: Option<flowkvm_security::Fingerprint>,
    /// Kept open for a pre-paired fleet (not shown on screen).
    pub fleet: bool,
}

impl PairingWindow {
    pub fn new(ttl: Duration) -> Self {
        let display = flowkvm_security::generate_pairing_code();
        let normalized = flowkvm_security::normalize_pairing_code(&display).expect("valid code");
        Self {
            normalized,
            display,
            expires: Instant::now() + ttl,
            expect_peer: None,
            fleet: false,
        }
    }

    /// Window for a one-click invite: a derived code, accepted only from `peer`.
    pub fn for_invite(code: &str, ttl: Duration, peer: flowkvm_security::Fingerprint) -> Self {
        let normalized = flowkvm_security::normalize_pairing_code(code).expect("valid code");
        Self {
            display: format!("{}-{}", &normalized[..4], &normalized[4..]),
            normalized,
            expires: Instant::now() + ttl,
            expect_peer: Some(peer),
            fleet: false,
        }
    }
    pub fn is_valid(&self) -> bool {
        Instant::now() < self.expires
    }
}

#[derive(Debug, Clone)]
pub struct HandshakeOk {
    pub session_id: u64,
    pub peer: Peer,
    pub peer_version: String,
    /// Connection purpose sent by the client (0 = input session, 1 = transfer connection).
    pub purpose: u8,
    pub newly_paired: bool,
    /// Session protocol both sides speak (1 = Windows key codes, 2 = HID codes + extras).
    pub protocol: u8,
}

async fn read<R: AsyncRead + Unpin>(
    r: &mut FrameReader<R>,
    t: Duration,
) -> Result<Message, HandshakeError> {
    let f = tokio::time::timeout(t, r.read_frame())
        .await
        .map_err(|_| HandshakeError::Timeout)??;
    if f.session_id != 0 {
        return Err(HandshakeError::Unexpected(
            "non-zero session during handshake".into(),
        ));
    }
    match f.message {
        Message::Error(e) => Err(remote_error(e)),
        m => Ok(m),
    }
}

fn remote_error(e: ErrorMsg) -> HandshakeError {
    match e.code {
        error_code::NOT_PAIRED => HandshakeError::NotPaired,
        error_code::PAIRING_NOT_ACTIVE => HandshakeError::PairingNotActive,
        error_code::PAIRING_FAILED => HandshakeError::PairingFailed,
        error_code::AUTH_FAILED => HandshakeError::AuthFailed,
        code => HandshakeError::Remote {
            code,
            message: e.message,
        },
    }
}

async fn send_error<W: AsyncWrite + Unpin>(w: &mut FrameWriter<W>, code: u16, msg: &str) {
    let _ = w
        .send(&Message::Error(ErrorMsg {
            code,
            message: msg.into(),
        }))
        .await;
}

fn hello(role: Role, machine_id: [u8; 16], nonce: [u8; 32], name: &str, purpose: u8) -> Message {
    Message::Hello(Hello {
        min_version: MIN_PROTOCOL_VERSION,
        max_version: PROTOCOL_VERSION,
        role,
        machine_id,
        nonce,
        name: name.into(),
        app_version: APP_VERSION.into(),
        purpose,
    })
}

/// The highest protocol both sides speak.
fn check_version(h: &Hello) -> Result<u8, HandshakeError> {
    let lo = h.min_version.max(MIN_PROTOCOL_VERSION);
    let hi = h.max_version.min(PROTOCOL_VERSION);
    if lo > hi {
        return Err(HandshakeError::Version(h.min_version, h.max_version));
    }
    Ok(hi)
}

/// Host side. `peer_fp` is the client's certificate fingerprint observed by TLS.
#[allow(clippy::too_many_arguments)]
pub async fn host_handshake<R, W>(
    r: &mut FrameReader<R>,
    w: &mut FrameWriter<W>,
    peer_fp: &Fingerprint,
    store: &Store,
    pairing: &parking_lot::Mutex<Option<PairingWindow>>,
    my_name: &str,
    timeout: Duration,
) -> Result<HandshakeOk, HandshakeError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let my_fp = store.identity.fingerprint;
    let ch = match read(r, timeout).await? {
        Message::Hello(h) => h,
        m => return Err(HandshakeError::Unexpected(format!("{:?}", m.msg_type()))),
    };
    let protocol = match check_version(&ch) {
        Ok(p) => p,
        Err(e) => {
            send_error(
                w,
                error_code::UNSUPPORTED_VERSION,
                "unsupported protocol version",
            )
            .await;
            return Err(e);
        }
    };
    if ch.role != Role::Client {
        send_error(w, error_code::PROTOCOL, "peer must be a client").await;
        return Err(HandshakeError::WrongRole);
    }
    let nonce_h = random_bytes::<32>();
    w.send(&hello(Role::Host, store.machine_id, nonce_h, my_name, 0))
        .await?;

    let mut newly_paired = false;
    let mut msg = read(r, timeout).await?;
    if let Message::PairRequest(pr) = msg {
        // Single attempt per code: the window is consumed whatever the outcome. A window bound
        // to one certificate ignores (and survives) attempts from any other.
        let window = {
            let mut g = pairing.lock();
            match &*g {
                Some(w) if w.expect_peer.is_some_and(|e| e != *peer_fp) => None,
                _ => g.take(),
            }
        };
        let Some(window) = window.filter(|w| w.is_valid()) else {
            send_error(
                w,
                error_code::PAIRING_NOT_ACTIVE,
                "host is not in pairing mode",
            )
            .await;
            return Err(HandshakeError::PairingNotActive);
        };
        let (pending, spake_b, confirm_h) =
            match PairingHostPending::respond(&window.normalized, &pr.spake_msg, &my_fp, peer_fp) {
                Ok(x) => x,
                Err(_) => {
                    send_error(w, error_code::PAIRING_FAILED, "pairing failed").await;
                    return Err(HandshakeError::PairingFailed);
                }
            };
        w.send(&Message::PairResponse(PairResponse {
            stage: 1,
            spake_msg: spake_b,
            confirm: confirm_h,
        }))
        .await?;
        let confirm_c = match read(r, timeout).await? {
            Message::PairResponse(p) if p.stage == 2 => p.confirm,
            _ => {
                send_error(w, error_code::PAIRING_FAILED, "pairing failed").await;
                return Err(HandshakeError::PairingFailed);
            }
        };
        let key = match pending.verify(&confirm_c) {
            Ok(k) => k,
            Err(_) => {
                send_error(w, error_code::PAIRING_FAILED, "pairing failed").await;
                return Err(HandshakeError::PairingFailed);
            }
        };
        let name = if pr.name.is_empty() {
            ch.name.clone()
        } else {
            pr.name
        };
        store
            .add_peer(ch.machine_id, name, Role::Client, *peer_fp, key)
            .map_err(|e| HandshakeError::Store(e.to_string()))?;
        newly_paired = true;
        msg = read(r, timeout).await?;
    }

    let Message::Authenticate(a) = msg else {
        send_error(w, error_code::PROTOCOL, "expected AUTHENTICATE").await;
        return Err(HandshakeError::Unexpected(format!("{:?}", msg.msg_type())));
    };
    let Some(peer) = store
        .find_by_fingerprint(peer_fp)
        .filter(|p| p.machine_id == ch.machine_id && p.role == Role::Client)
    else {
        send_error(w, error_code::NOT_PAIRED, "device is not paired").await;
        return Err(HandshakeError::NotPaired);
    };
    let t0 = AuthTranscript {
        nonce_h: &nonce_h,
        nonce_c: &ch.nonce,
        fp_h: &my_fp,
        fp_c: peer_fp,
        session_id: 0,
    };
    if a.session_id != 0 || verify_auth_mac(&peer.key, AuthRole::Client, &t0, &a.mac).is_err() {
        send_error(w, error_code::AUTH_FAILED, "authentication failed").await;
        return Err(HandshakeError::AuthFailed);
    }
    let session_id = random_session_id();
    let t1 = AuthTranscript { session_id, ..t0 };
    w.send(&Message::Authenticate(Authenticate {
        session_id,
        mac: auth_mac(&peer.key, AuthRole::Host, &t1),
    }))
    .await?;
    store.update_peer_name(&peer.machine_id, &ch.name);
    w.set_session(session_id);
    Ok(HandshakeOk {
        session_id,
        peer,
        peer_version: ch.app_version,
        purpose: ch.purpose,
        newly_paired,
        protocol,
    })
}

/// Client side. `peer_fp` is the host's certificate fingerprint observed by TLS.
/// `pairing_code` (normalized) makes the client pair before authenticating.
pub async fn client_handshake<R, W>(
    r: &mut FrameReader<R>,
    w: &mut FrameWriter<W>,
    peer_fp: &Fingerprint,
    store: &Store,
    pairing_code: Option<&str>,
    my_name: &str,
    timeout: Duration,
) -> Result<HandshakeOk, HandshakeError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    client_handshake_for(r, w, peer_fp, store, pairing_code, my_name, timeout, 0).await
}

/// Client side with an explicit connection purpose. A non-zero purpose adds a byte to HELLO
/// that hosts older than 0.3 reject, so only use it with hosts known to be 0.3+.
#[allow(clippy::too_many_arguments)]
pub async fn client_handshake_for<R, W>(
    r: &mut FrameReader<R>,
    w: &mut FrameWriter<W>,
    peer_fp: &Fingerprint,
    store: &Store,
    pairing_code: Option<&str>,
    my_name: &str,
    timeout: Duration,
    purpose: u8,
) -> Result<HandshakeOk, HandshakeError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let my_fp = store.identity.fingerprint;
    let nonce_c = random_bytes::<32>();
    w.send(&hello(
        Role::Client,
        store.machine_id,
        nonce_c,
        my_name,
        purpose,
    ))
    .await?;
    let hh = match read(r, timeout).await? {
        Message::Hello(h) => h,
        m => return Err(HandshakeError::Unexpected(format!("{:?}", m.msg_type()))),
    };
    let protocol = check_version(&hh)?;
    if hh.role != Role::Host {
        return Err(HandshakeError::WrongRole);
    }

    let mut newly_paired = false;
    if let Some(code) = pairing_code {
        let (pc, spake_a) = PairingClient::start(code);
        w.send(&Message::PairRequest(PairRequest {
            spake_msg: spake_a,
            name: my_name.into(),
        }))
        .await?;
        let (spake_b, confirm_h) = match read(r, timeout).await? {
            Message::PairResponse(p) if p.stage == 1 => (p.spake_msg, p.confirm),
            m => return Err(HandshakeError::Unexpected(format!("{:?}", m.msg_type()))),
        };
        let (key, confirm_c) = match pc.finish(&spake_b, &confirm_h, peer_fp, &my_fp) {
            Ok(x) => x,
            Err(_) => {
                send_error(w, error_code::PAIRING_FAILED, "pairing failed").await;
                return Err(HandshakeError::PairingFailed);
            }
        };
        w.send(&Message::PairResponse(PairResponse {
            stage: 2,
            spake_msg: Vec::new(),
            confirm: confirm_c,
        }))
        .await?;
        store
            .add_peer(hh.machine_id, hh.name.clone(), Role::Host, *peer_fp, key)
            .map_err(|e| HandshakeError::Store(e.to_string()))?;
        newly_paired = true;
    }

    let Some(peer) = store
        .find_by_fingerprint(peer_fp)
        .filter(|p| p.machine_id == hh.machine_id && p.role == Role::Host)
    else {
        return Err(HandshakeError::NotPaired);
    };
    let t0 = AuthTranscript {
        nonce_h: &hh.nonce,
        nonce_c: &nonce_c,
        fp_h: peer_fp,
        fp_c: &my_fp,
        session_id: 0,
    };
    w.send(&Message::Authenticate(Authenticate {
        session_id: 0,
        mac: auth_mac(&peer.key, AuthRole::Client, &t0),
    }))
    .await?;
    let a = match read(r, timeout).await? {
        Message::Authenticate(a) => a,
        m => return Err(HandshakeError::Unexpected(format!("{:?}", m.msg_type()))),
    };
    let t1 = AuthTranscript {
        session_id: a.session_id,
        ..t0
    };
    if a.session_id == 0 || verify_auth_mac(&peer.key, AuthRole::Host, &t1, &a.mac).is_err() {
        return Err(HandshakeError::AuthFailed);
    }
    store.update_peer_name(&peer.machine_id, &hh.name);
    w.set_session(a.session_id);
    Ok(HandshakeOk {
        session_id: a.session_id,
        peer,
        peer_version: hh.app_version,
        purpose,
        newly_paired,
        protocol,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn temp_store() -> Arc<Store> {
        let dir = std::env::temp_dir().join(format!("flowkvm-hs-{}", uuid::Uuid::new_v4()));
        Arc::new(Store::open(&dir).unwrap())
    }

    async fn run(
        host: Arc<Store>,
        client: Arc<Store>,
        window: Option<PairingWindow>,
        code: Option<String>,
    ) -> (
        Result<HandshakeOk, HandshakeError>,
        Result<HandshakeOk, HandshakeError>,
    ) {
        let (a, b) = tokio::io::duplex(1 << 16);
        let (ar, aw) = tokio::io::split(a);
        let (br, bw) = tokio::io::split(b);
        let pairing = Arc::new(parking_lot::Mutex::new(window));
        let hfp = host.identity.fingerprint;
        let cfp = client.identity.fingerprint;
        let t = Duration::from_secs(5);
        let h = {
            let host = host.clone();
            let pairing = pairing.clone();
            tokio::spawn(async move {
                let mut r = FrameReader::new(ar);
                let mut w = FrameWriter::new(aw);
                host_handshake(&mut r, &mut w, &cfp, &host, &pairing, "HOST", t).await
            })
        };
        let c = tokio::spawn(async move {
            let mut r = FrameReader::new(br);
            let mut w = FrameWriter::new(bw);
            client_handshake(&mut r, &mut w, &hfp, &client, code.as_deref(), "LAPTOP", t).await
        });
        (h.await.unwrap(), c.await.unwrap())
    }

    #[test]
    fn protocol_is_the_highest_both_speak() {
        let hello = |min, max| Hello {
            min_version: min,
            max_version: max,
            role: Role::Client,
            machine_id: [0; 16],
            nonce: [0; 32],
            name: String::new(),
            app_version: String::new(),
            purpose: 0,
        };
        // A 0.3 peer only speaks 1.
        assert_eq!(check_version(&hello(1, 1)).unwrap(), 1);
        assert_eq!(check_version(&hello(1, 2)).unwrap(), PROTOCOL_VERSION);
        // A future peer that speaks 1..=9 still talks to us at our best.
        assert_eq!(check_version(&hello(1, 9)).unwrap(), PROTOCOL_VERSION);
        assert!(check_version(&hello(PROTOCOL_VERSION + 1, 9)).is_err());
    }

    #[tokio::test]
    async fn pair_then_authenticate_then_reconnect_without_code() {
        let host = temp_store();
        let client = temp_store();
        let win = PairingWindow::new(Duration::from_secs(60));
        let code = win.normalized.clone();
        let (h, c) = run(host.clone(), client.clone(), Some(win), Some(code)).await;
        let (h, c) = (h.unwrap(), c.unwrap());
        assert!(h.newly_paired && c.newly_paired);
        assert_eq!(h.session_id, c.session_id);
        assert_eq!(h.peer.name, "LAPTOP");
        assert_eq!(c.peer.name, "HOST");
        // Second connection: no code, fresh session id.
        let (h2, c2) = run(host, client, None, None).await;
        let (h2, c2) = (h2.unwrap(), c2.unwrap());
        assert_eq!(h2.session_id, c2.session_id);
        assert_ne!(h2.session_id, h.session_id);
    }

    /// One-click invites: the derived code is public, so the window must only accept the
    /// invited PC's certificate, and must survive an attempt from any other.
    #[tokio::test]
    async fn invite_window_accepts_only_the_invited_certificate() {
        let host = temp_store();
        let invited = temp_store();
        let impostor = temp_store();
        let code = flowkvm_security::derive_pairing_code(
            42,
            &host.identity.fingerprint,
            &invited.identity.fingerprint,
        );
        let win =
            PairingWindow::for_invite(&code, Duration::from_secs(60), invited.identity.fingerprint);
        let pairing = Some(win);
        let (h, c) = run(
            host.clone(),
            impostor.clone(),
            pairing.clone(),
            Some(code.clone()),
        )
        .await;
        assert!(h.is_err() && c.is_err(), "impostor must not pair");
        assert!(host.peers().is_empty());
        let (h, c) = run(host.clone(), invited.clone(), pairing, Some(code)).await;
        assert!(h.unwrap().newly_paired && c.unwrap().newly_paired);
    }

    #[tokio::test]
    async fn wrong_code_fails_and_consumes_window() {
        let host = temp_store();
        let client = temp_store();
        let win = PairingWindow::new(Duration::from_secs(60));
        let wrong = if win.normalized == "00000000" {
            "11111111"
        } else {
            "00000000"
        };
        let (h, c) = run(host.clone(), client.clone(), Some(win), Some(wrong.into())).await;
        assert!(h.is_err());
        assert!(c.is_err());
        assert!(host.peers().is_empty());
        assert!(client.peers().is_empty());
    }

    #[tokio::test]
    async fn unpaired_client_is_rejected() {
        let (h, c) = run(temp_store(), temp_store(), None, None).await;
        assert!(h.is_err());
        assert!(matches!(c, Err(HandshakeError::NotPaired)));
    }

    #[tokio::test]
    async fn pairing_requires_active_window() {
        let (h, c) = run(temp_store(), temp_store(), None, Some("ABCDEFGH".into())).await;
        assert!(matches!(h, Err(HandshakeError::PairingNotActive)));
        assert!(matches!(c, Err(HandshakeError::PairingNotActive)));
    }

    #[tokio::test]
    async fn host_that_forgot_client_rejects_authentication() {
        let host = temp_store();
        let client = temp_store();
        let win = PairingWindow::new(Duration::from_secs(60));
        let code = win.normalized.clone();
        let (h, _) = run(host.clone(), client.clone(), Some(win), Some(code)).await;
        let id = h.unwrap().peer.machine_id;
        host.remove_peer(&id).unwrap();
        let (h, c) = run(host, client, None, None).await;
        assert!(matches!(h, Err(HandshakeError::NotPaired)));
        assert!(matches!(c, Err(HandshakeError::NotPaired)));
    }
}
