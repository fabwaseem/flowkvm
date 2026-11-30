//! Wake-on-LAN: remembers the network adapters of paired PCs (they report them in
//! DeviceStatus) and wakes a sleeping PC with a magic packet.

use parking_lot::Mutex;
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::path::{Path, PathBuf};

/// Hardware addresses per paired PC (hex machine id), kept in `wake.toml`.
pub struct WakeBook {
    path: PathBuf,
    macs: Mutex<HashMap<String, Vec<[u8; 6]>>>,
}

impl WakeBook {
    pub fn open(home: &Path) -> Self {
        let path = home.join("wake.toml");
        let macs = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| toml::from_str::<HashMap<String, Vec<String>>>(&s).ok())
            .map(|m| {
                m.into_iter()
                    .map(|(k, v)| (k, v.iter().filter_map(|a| parse_mac(a)).collect()))
                    .collect()
            })
            .unwrap_or_default();
        Self {
            path,
            macs: Mutex::new(macs),
        }
    }

    /// Remember a PC's adapters (saved only when they changed).
    pub fn remember(&self, machine_id: &str, macs: &[[u8; 6]]) {
        if macs.is_empty() {
            return;
        }
        let mut m = self.macs.lock();
        if m.get(machine_id).is_some_and(|v| v == macs) {
            return;
        }
        m.insert(machine_id.to_string(), macs.to_vec());
        let out: HashMap<&String, Vec<String>> = m
            .iter()
            .map(|(k, v)| (k, v.iter().map(format_mac).collect()))
            .collect();
        if let Ok(s) = toml::to_string(&out) {
            let _ = crate::config::write_atomic(&self.path, s.as_bytes());
        }
    }

    pub fn can_wake(&self, machine_id: &str) -> bool {
        self.macs
            .lock()
            .get(machine_id)
            .is_some_and(|v| !v.is_empty())
    }

    /// Send magic packets for every adapter of the PC. Returns how many were sent.
    pub fn wake(&self, machine_id: &str) -> Result<usize, String> {
        let macs = self
            .macs
            .lock()
            .get(machine_id)
            .cloned()
            .filter(|v| !v.is_empty())
            .ok_or("FlowKVM doesn't know this PC's network adapter yet. Connect to it once while it is awake.")?;
        let sock = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|e| e.to_string())?;
        sock.set_broadcast(true).map_err(|e| e.to_string())?;
        let mut targets = vec![Ipv4Addr::BROADCAST];
        for i in flowkvm_networking::discovery::list_interfaces() {
            if let Some(b) = i.broadcast.filter(|b| !targets.contains(b)) {
                targets.push(b);
            }
        }
        let mut sent = 0;
        for mac in &macs {
            let p = magic_packet(mac);
            for t in &targets {
                for port in [9u16, 7] {
                    if sock.send_to(&p, SocketAddrV4::new(*t, port)).is_ok() {
                        sent += 1;
                    }
                }
            }
        }
        if sent == 0 {
            return Err("Couldn't send the wake-up packet on any network.".into());
        }
        Ok(sent)
    }
}

pub fn format_mac(m: &[u8; 6]) -> String {
    m.iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

pub fn parse_mac(s: &str) -> Option<[u8; 6]> {
    let v: Vec<u8> = s
        .split([':', '-'])
        .filter_map(|h| u8::from_str_radix(h, 16).ok())
        .collect();
    v.try_into().ok()
}

/// Six 0xFF bytes followed by the address sixteen times.
pub fn magic_packet(mac: &[u8; 6]) -> [u8; 102] {
    let mut p = [0xFFu8; 102];
    for i in 0..16 {
        p[6 + i * 6..12 + i * 6].copy_from_slice(mac);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magic_packet_layout() {
        let mac = [1, 2, 3, 4, 5, 6];
        let p = magic_packet(&mac);
        assert_eq!(&p[..6], &[0xFF; 6]);
        assert_eq!(&p[6..12], &mac);
        assert_eq!(&p[96..102], &mac);
    }

    #[test]
    fn remembers_adapters_across_restarts() {
        let dir = std::env::temp_dir().join(format!("flowkvm-wake-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let b = WakeBook::open(&dir);
        assert!(!b.can_wake("ab"));
        b.remember("ab", &[[1, 2, 3, 4, 5, 6]]);
        assert!(WakeBook::open(&dir).can_wake("ab"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
