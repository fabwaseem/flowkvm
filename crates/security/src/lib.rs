//! Security primitives for FlowKVM.
//!
//! * Device identity: a self-signed ECDSA P-256 certificate per installation.
//! * Transport: rustls TLS 1.3 only, mutual authentication. The TLS verifiers check the
//!   handshake signature (proof of key possession) but accept any certificate; the session
//!   layer then admits only peers whose certificate fingerprint is in the paired list, or runs
//!   the pairing exchange.
//! * Pairing: SPAKE2 over a short one-time code, with key confirmation bound to both TLS
//!   certificate fingerprints. A man in the middle gets one online guess per code.
//! * Authentication: HMAC-SHA256 over both nonces, both fingerprints and the session id using
//!   the long-term pairing key.

pub mod secret_store;
mod tls;

pub use tls::{client_config, server_config, TLS_SERVER_NAME};

use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::{Digest, Sha256};
use spake2::{Ed25519Group, Identity as SpakeId, Password, Spake2};
use thiserror::Error;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Error)]
pub enum SecurityError {
    #[error("certificate generation failed: {0}")]
    CertGen(String),
    #[error("tls configuration failed: {0}")]
    Tls(#[from] rustls::Error),
    #[error("pairing failed: wrong code or tampered connection")]
    PairingFailed,
    #[error("authentication failed")]
    AuthFailed,
    #[error("secret storage error: {0}")]
    SecretStore(String),
}

pub type Fingerprint = [u8; 32];
/// Long-term symmetric key shared by a paired host/client.
pub type PairKey = [u8; 32];

/// This installation's TLS identity.
#[derive(Clone)]
pub struct DeviceIdentity {
    pub cert_der: Vec<u8>,
    pub key_der: Vec<u8>,
    pub fingerprint: Fingerprint,
}

impl std::fmt::Debug for DeviceIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceIdentity")
            .field("fingerprint", &fingerprint_display(&self.fingerprint))
            .finish_non_exhaustive()
    }
}

impl DeviceIdentity {
    pub fn generate() -> Result<Self, SecurityError> {
        let ck = rcgen::generate_simple_self_signed(vec!["flowkvm.local".to_string()])
            .map_err(|e| SecurityError::CertGen(e.to_string()))?;
        let cert_der = ck.cert.der().to_vec();
        let key_der = ck.key_pair.serialize_der();
        Ok(Self::from_parts(cert_der, key_der))
    }

    pub fn from_parts(cert_der: Vec<u8>, key_der: Vec<u8>) -> Self {
        let fingerprint = fingerprint(&cert_der);
        Self {
            cert_der,
            key_der,
            fingerprint,
        }
    }
}

pub fn fingerprint(cert_der: &[u8]) -> Fingerprint {
    Sha256::digest(cert_der).into()
}

/// Short human-readable fingerprint, e.g. `3F2A-91C0-77DE-0B14`.
pub fn fingerprint_display(fp: &Fingerprint) -> String {
    fp[..8]
        .chunks(2)
        .map(|c| format!("{:02X}{:02X}", c[0], c[1]))
        .collect::<Vec<_>>()
        .join("-")
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn unhex<const N: usize>(s: &str) -> Option<[u8; N]> {
    if s.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    rand::rngs::OsRng.fill_bytes(&mut b);
    b
}

/// Random non-zero session identifier.
pub fn random_session_id() -> u64 {
    loop {
        let v = u64::from_le_bytes(random_bytes::<8>());
        if v != 0 {
            return v;
        }
    }
}

const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Relay room for two paired PCs: SHA-256 over both certificate fingerprints (in a fixed
/// order), as hex. Only these two PCs know both fingerprints, so only they can name the room.
pub fn relay_room(a: &Fingerprint, b: &Fingerprint) -> String {
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let mut h = Sha256::new();
    h.update(b"flowkvm-relay-room-v1");
    h.update(lo);
    h.update(hi);
    hex(&h.finalize())
}

/// One-time pairing code: 8 Crockford base32 characters (40 bits), shown as `XXXX-XXXX`.
pub fn generate_pairing_code() -> String {
    let b = random_bytes::<5>();
    let mut v: u64 = 0;
    for x in b {
        v = (v << 8) | x as u64;
    }
    let chars: String = (0..8)
        .rev()
        .map(|i| CROCKFORD[((v >> (i * 5)) & 31) as usize] as char)
        .collect();
    format!("{}-{}", &chars[..4], &chars[4..])
}

/// Normalize user input: uppercase, drop separators/spaces, map ambiguous letters (O→0, I/L→1).
/// Returns `None` unless exactly 8 valid characters remain.
pub fn normalize_pairing_code(input: &str) -> Option<String> {
    let mut out = String::with_capacity(8);
    for c in input.chars() {
        let c = c.to_ascii_uppercase();
        let c = match c {
            '-' | ' ' | '_' => continue,
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        if !CROCKFORD.contains(&(c as u8)) || !c.is_ascii() {
            return None;
        }
        out.push(c);
    }
    (out.len() == 8).then_some(out)
}

/// Pairing secret for one-click connections. Both PCs derive it from the invite nonce and both
/// certificate fingerprints, so nobody has to type it. It is NOT secret (beacons are public):
/// safety comes from each side only pairing with the certificate it expects (the host checks
/// the client's fingerprint, the client checks the host's) and from [`security_number`].
pub fn derive_pairing_code(nonce: u32, host_fp: &Fingerprint, client_fp: &Fingerprint) -> String {
    let mut h = Sha256::new();
    h.update(b"flowkvm-invite-code-v1");
    h.update(nonce.to_le_bytes());
    h.update(host_fp);
    h.update(client_fp);
    let d = h.finalize();
    let v = d[..5].iter().fold(0u64, |v, x| (v << 8) | *x as u64);
    (0..8)
        .rev()
        .map(|i| CROCKFORD[((v >> (i * 5)) & 31) as usize] as char)
        .collect()
}

/// Six digits shown on both PCs while connecting ("123 456"). The same pair of certificates
/// always gives the same number on both sides; a different (impostor) certificate does not.
pub fn security_number(a: &Fingerprint, b: &Fingerprint) -> String {
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let mut h = Sha256::new();
    h.update(b"flowkvm-security-number-v1");
    h.update(lo);
    h.update(hi);
    let d = h.finalize();
    let n = u32::from_le_bytes([d[0], d[1], d[2], d[3]]) % 1_000_000;
    format!("{:03} {:03}", n / 1000, n % 1000)
}

const ID_CLIENT: &[u8] = b"flowkvm-client";
const ID_HOST: &[u8] = b"flowkvm-host";

fn confirm_mac(k: &[u8], label: &[u8], fp_h: &Fingerprint, fp_c: &Fingerprint) -> [u8; 32] {
    let mut m = HmacSha256::new_from_slice(k).expect("hmac key");
    m.update(label);
    m.update(fp_h);
    m.update(fp_c);
    m.finalize().into_bytes().into()
}

fn verify_mac(k: &[u8], label: &[u8], fp_h: &Fingerprint, fp_c: &Fingerprint, tag: &[u8]) -> bool {
    let mut m = HmacSha256::new_from_slice(k).expect("hmac key");
    m.update(label);
    m.update(fp_h);
    m.update(fp_c);
    m.verify_slice(tag).is_ok()
}

fn derive_pair_key(spake_key: &[u8]) -> PairKey {
    let hk = hkdf::Hkdf::<Sha256>::new(Some(b"flowkvm-pair-salt-v1"), spake_key);
    let mut out = [0u8; 32];
    hk.expand(b"flowkvm-pair-key-v1", &mut out).expect("hkdf");
    out
}

/// Client side of pairing (the user typed the code shown on the host).
pub struct PairingClient {
    spake: Spake2<Ed25519Group>,
}

impl PairingClient {
    /// Returns the state and the SPAKE2 message for PAIR_REQUEST.
    pub fn start(normalized_code: &str) -> (Self, Vec<u8>) {
        let (spake, msg) = Spake2::<Ed25519Group>::start_a(
            &Password::new(normalized_code.as_bytes()),
            &SpakeId::new(ID_CLIENT),
            &SpakeId::new(ID_HOST),
        );
        (Self { spake }, msg)
    }

    /// Process the host reply; returns the pairing key and the client confirmation tag.
    pub fn finish(
        self,
        host_msg: &[u8],
        host_confirm: &[u8; 32],
        fp_h: &Fingerprint,
        fp_c: &Fingerprint,
    ) -> Result<(PairKey, [u8; 32]), SecurityError> {
        let k = self
            .spake
            .finish(host_msg)
            .map_err(|_| SecurityError::PairingFailed)?;
        if !verify_mac(&k, b"flowkvm-pair-confirm|host", fp_h, fp_c, host_confirm) {
            return Err(SecurityError::PairingFailed);
        }
        let confirm = confirm_mac(&k, b"flowkvm-pair-confirm|client", fp_h, fp_c);
        Ok((derive_pair_key(&k), confirm))
    }
}

/// Host side of pairing after it has produced its reply; waits for the client confirmation.
pub struct PairingHostPending {
    k: Vec<u8>,
    fp_h: Fingerprint,
    fp_c: Fingerprint,
}

impl PairingHostPending {
    /// Respond to PAIR_REQUEST. Returns pending state, SPAKE2 message and host confirmation.
    pub fn respond(
        normalized_code: &str,
        client_msg: &[u8],
        fp_h: &Fingerprint,
        fp_c: &Fingerprint,
    ) -> Result<(Self, Vec<u8>, [u8; 32]), SecurityError> {
        let (spake, msg) = Spake2::<Ed25519Group>::start_b(
            &Password::new(normalized_code.as_bytes()),
            &SpakeId::new(ID_CLIENT),
            &SpakeId::new(ID_HOST),
        );
        let k = spake
            .finish(client_msg)
            .map_err(|_| SecurityError::PairingFailed)?;
        let confirm = confirm_mac(&k, b"flowkvm-pair-confirm|host", fp_h, fp_c);
        Ok((
            Self {
                k,
                fp_h: *fp_h,
                fp_c: *fp_c,
            },
            msg,
            confirm,
        ))
    }

    pub fn verify(self, client_confirm: &[u8; 32]) -> Result<PairKey, SecurityError> {
        if verify_mac(
            &self.k,
            b"flowkvm-pair-confirm|client",
            &self.fp_h,
            &self.fp_c,
            client_confirm,
        ) {
            Ok(derive_pair_key(&self.k))
        } else {
            Err(SecurityError::PairingFailed)
        }
    }
}

/// Which side computes an authentication MAC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthRole {
    Host,
    Client,
}

/// Inputs bound into the AUTHENTICATE MAC.
pub struct AuthTranscript<'a> {
    pub nonce_h: &'a [u8; 32],
    pub nonce_c: &'a [u8; 32],
    pub fp_h: &'a Fingerprint,
    pub fp_c: &'a Fingerprint,
    pub session_id: u64,
}

fn auth_hmac(key: &PairKey, role: AuthRole, t: &AuthTranscript<'_>) -> HmacSha256 {
    let mut m = HmacSha256::new_from_slice(key).expect("hmac key");
    m.update(match role {
        AuthRole::Host => b"flowkvm-auth-v1|host",
        AuthRole::Client => b"flowkvm-auth-v1|client",
    });
    m.update(t.nonce_h);
    m.update(t.nonce_c);
    m.update(t.fp_h);
    m.update(t.fp_c);
    m.update(&t.session_id.to_le_bytes());
    m
}

pub fn auth_mac(key: &PairKey, role: AuthRole, t: &AuthTranscript<'_>) -> [u8; 32] {
    auth_hmac(key, role, t).finalize().into_bytes().into()
}

/// Constant-time verification.
pub fn verify_auth_mac(
    key: &PairKey,
    role: AuthRole,
    t: &AuthTranscript<'_>,
    tag: &[u8; 32],
) -> Result<(), SecurityError> {
    auth_hmac(key, role, t)
        .verify_slice(tag)
        .map_err(|_| SecurityError::AuthFailed)
}

#[cfg(test)]
mod tests;
