//! Persistent identity and paired-device store. Secrets are DPAPI-protected on Windows and
//! never logged.

use crate::config::write_atomic;
use flowkvm_protocol::Role;
use flowkvm_security::{
    fingerprint_display, hex, secret_store::SecretStore, unhex, DeviceIdentity, Fingerprint,
    PairKey,
};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
struct IdentityFile {
    machine_id: String,
    cert: String,
    key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PeerRecord {
    machine_id: String,
    name: String,
    role: Role,
    fingerprint: String,
    key: String,
    paired_at: u64,
}

#[derive(Serialize, Deserialize, Default)]
struct PeersFile {
    #[serde(default)]
    peers: Vec<PeerRecord>,
}

/// A paired device (secret key kept in memory only).
#[derive(Clone)]
pub struct Peer {
    pub machine_id: [u8; 16],
    pub name: String,
    pub role: Role,
    pub fingerprint: Fingerprint,
    pub key: PairKey,
    pub paired_at: u64,
}

impl std::fmt::Debug for Peer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Peer")
            .field("machine_id", &hex(&self.machine_id))
            .field("name", &self.name)
            .field("fingerprint", &fingerprint_display(&self.fingerprint))
            .finish_non_exhaustive()
    }
}

/// Public view of a peer for the UI (no secrets).
#[derive(Debug, Clone, Serialize)]
pub struct PeerView {
    pub machine_id: String,
    pub name: String,
    pub role: Role,
    pub fingerprint: String,
    pub paired_at: u64,
}

impl From<&Peer> for PeerView {
    fn from(p: &Peer) -> Self {
        Self {
            machine_id: hex(&p.machine_id),
            name: p.name.clone(),
            role: p.role,
            fingerprint: fingerprint_display(&p.fingerprint),
            paired_at: p.paired_at,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("corrupt store file {0}")]
    Corrupt(String),
    #[error("security: {0}")]
    Security(#[from] flowkvm_security::SecurityError),
}

pub struct Store {
    dir: PathBuf,
    pub machine_id: [u8; 16],
    pub identity: DeviceIdentity,
    peers: RwLock<Vec<Peer>>,
    secrets: SecretStore,
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl Store {
    pub fn open(home: &Path) -> Result<Self, StoreError> {
        std::fs::create_dir_all(home)?;
        let secrets = SecretStore::open(home)?;
        let id_path = home.join("identity.toml");
        let (machine_id, identity) = match std::fs::read_to_string(&id_path) {
            Ok(s) => {
                let f: IdentityFile =
                    toml::from_str(&s).map_err(|_| StoreError::Corrupt("identity.toml".into()))?;
                let mid = unhex::<16>(&f.machine_id)
                    .ok_or_else(|| StoreError::Corrupt("identity machine_id".into()))?;
                let cert =
                    decode_hex_vec(&f.cert).ok_or_else(|| StoreError::Corrupt("cert".into()))?;
                let key_blob =
                    decode_hex_vec(&f.key).ok_or_else(|| StoreError::Corrupt("key".into()))?;
                let key = secrets.unprotect(&key_blob)?;
                (mid, DeviceIdentity::from_parts(cert, key))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let mid = *uuid::Uuid::new_v4().as_bytes();
                let identity = DeviceIdentity::generate()?;
                let f = IdentityFile {
                    machine_id: hex(&mid),
                    cert: hex(&identity.cert_der),
                    key: hex(&secrets.protect(&identity.key_der)?),
                };
                write_atomic(&id_path, toml::to_string(&f).unwrap().as_bytes())?;
                (mid, identity)
            }
            Err(e) => return Err(e.into()),
        };
        let peers = load_peers(&home.join("peers.toml"), &secrets)?;
        Ok(Self {
            dir: home.to_path_buf(),
            machine_id,
            identity,
            peers: RwLock::new(peers),
            secrets,
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn peers(&self) -> Vec<Peer> {
        self.peers.read().clone()
    }

    pub fn peer_views(&self) -> Vec<PeerView> {
        self.peers.read().iter().map(PeerView::from).collect()
    }

    pub fn find_by_fingerprint(&self, fp: &Fingerprint) -> Option<Peer> {
        self.peers
            .read()
            .iter()
            .find(|p| &p.fingerprint == fp)
            .cloned()
    }

    pub fn find_by_machine(&self, id: &[u8; 16]) -> Option<Peer> {
        self.peers
            .read()
            .iter()
            .find(|p| &p.machine_id == id)
            .cloned()
    }

    /// Add or replace (by machine id) a peer and persist.
    pub fn add_peer(
        &self,
        machine_id: [u8; 16],
        name: String,
        role: Role,
        fingerprint: Fingerprint,
        key: PairKey,
    ) -> Result<(), StoreError> {
        {
            let mut peers = self.peers.write();
            peers.retain(|p| p.machine_id != machine_id && p.fingerprint != fingerprint);
            peers.push(Peer {
                machine_id,
                name,
                role,
                fingerprint,
                key,
                paired_at: now_secs(),
            });
        }
        self.save_peers()
    }

    pub fn remove_peer(&self, machine_id: &[u8; 16]) -> Result<bool, StoreError> {
        let removed = {
            let mut peers = self.peers.write();
            let n = peers.len();
            peers.retain(|p| &p.machine_id != machine_id);
            n != peers.len()
        };
        if removed {
            self.save_peers()?;
        }
        Ok(removed)
    }

    /// Change a peer's role (after host and client swapped). Returns whether it changed.
    pub fn set_peer_role(&self, machine_id: &[u8; 16], role: Role) -> Result<bool, StoreError> {
        let changed = {
            let mut peers = self.peers.write();
            match peers.iter_mut().find(|p| &p.machine_id == machine_id) {
                Some(p) if p.role != role => {
                    p.role = role;
                    true
                }
                _ => false,
            }
        };
        if changed {
            self.save_peers()?;
        }
        Ok(changed)
    }

    pub fn update_peer_name(&self, machine_id: &[u8; 16], name: &str) {
        let changed = {
            let mut peers = self.peers.write();
            match peers.iter_mut().find(|p| &p.machine_id == machine_id) {
                Some(p) if p.name != name => {
                    p.name = name.to_string();
                    true
                }
                _ => false,
            }
        };
        if changed {
            let _ = self.save_peers();
        }
    }

    fn save_peers(&self) -> Result<(), StoreError> {
        let peers = self.peers.read().clone();
        let mut file = PeersFile::default();
        for p in peers {
            file.peers.push(PeerRecord {
                machine_id: hex(&p.machine_id),
                name: p.name,
                role: p.role,
                fingerprint: hex(&p.fingerprint),
                key: hex(&self.secrets.protect(&p.key)?),
                paired_at: p.paired_at,
            });
        }
        write_atomic(
            &self.dir.join("peers.toml"),
            toml::to_string_pretty(&file).unwrap().as_bytes(),
        )?;
        Ok(())
    }
}

fn decode_hex_vec(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok())
        .collect()
}

fn load_peers(path: &Path, secrets: &SecretStore) -> Result<Vec<Peer>, StoreError> {
    let s = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let f: PeersFile = toml::from_str(&s).map_err(|_| StoreError::Corrupt("peers.toml".into()))?;
    let mut out = Vec::new();
    for r in f.peers {
        let (Some(mid), Some(fp), Some(blob)) = (
            unhex::<16>(&r.machine_id),
            unhex::<32>(&r.fingerprint),
            decode_hex_vec(&r.key),
        ) else {
            tracing::warn!("skipping malformed peer record");
            continue;
        };
        let Ok(key) = secrets.unprotect(&blob) else {
            tracing::warn!(name = %r.name, "cannot decrypt pairing key (different user/machine?); peer skipped");
            continue;
        };
        let Ok(key) = <[u8; 32]>::try_from(key.as_slice()) else {
            continue;
        };
        out.push(Peer {
            machine_id: mid,
            name: r.name,
            role: r.role,
            fingerprint: fp,
            key,
            paired_at: r.paired_at,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_persists_and_peers_roundtrip() {
        let dir = std::env::temp_dir().join(format!("flowkvm-store-{}", uuid::Uuid::new_v4()));
        let s = Store::open(&dir).unwrap();
        let mid = s.machine_id;
        let fp = s.identity.fingerprint;
        s.add_peer([1; 16], "laptop".into(), Role::Client, [2; 32], [3; 32])
            .unwrap();
        drop(s);
        let s2 = Store::open(&dir).unwrap();
        assert_eq!(s2.machine_id, mid);
        assert_eq!(s2.identity.fingerprint, fp);
        let p = s2.find_by_fingerprint(&[2; 32]).unwrap();
        assert_eq!(p.key, [3; 32]);
        assert_eq!(p.name, "laptop");
        // secret key not stored in clear
        let raw = std::fs::read_to_string(dir.join("peers.toml")).unwrap();
        assert!(!raw.contains(&hex(&[3u8; 32])));
        assert!(s2.remove_peer(&[1; 16]).unwrap());
        assert!(s2.find_by_machine(&[1; 16]).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
