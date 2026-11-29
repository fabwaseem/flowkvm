//! LAN discovery.
//!
//! The host broadcasts a small beacon once per second on every IPv4 interface (or only the
//! selected one). Clients listen and use the beacon's source address + TCP port to connect.
//! Beacons are unauthenticated hints only: trust always comes from the pinned TLS certificate.

use crate::NetResult;
use flowkvm_protocol::{ByteReader, ByteWriter};
use serde::Serialize;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;
use tokio::net::UdpSocket;

const MAGIC: &[u8; 4] = b"FKVM";
const BEACON_VERSION: u8 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Beacon {
    pub machine_id: [u8; 16],
    pub tcp_port: u16,
    pub fingerprint: [u8; 32],
    pub name: String,
}

impl Beacon {
    pub fn encode(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(96);
        let mut w = ByteWriter::new(&mut v);
        w.bytes(MAGIC);
        w.u8(BEACON_VERSION);
        w.bytes(&self.machine_id);
        w.u16(self.tcp_port);
        w.bytes(&self.fingerprint);
        w.str16(&self.name, 64);
        v
    }

    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = ByteReader::new(b);
        if &r.array::<4>().ok()? != MAGIC || r.u8().ok()? != BEACON_VERSION {
            return None;
        }
        let beacon = Beacon {
            machine_id: r.array().ok()?,
            tcp_port: r.u16().ok()?,
            fingerprint: r.array().ok()?,
            name: r.str16(64).ok()?,
        };
        r.finish().ok()?;
        Some(beacon)
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct InterfaceInfo {
    pub name: String,
    pub ip: Ipv4Addr,
    pub broadcast: Option<Ipv4Addr>,
    pub prefix_len: u8,
}

/// Non-loopback IPv4 interfaces.
pub fn list_interfaces() -> Vec<InterfaceInfo> {
    let Ok(ifs) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    ifs.into_iter()
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) if !v4.ip.is_loopback() && !v4.ip.is_link_local() => {
                Some(InterfaceInfo {
                    name: i.name,
                    ip: v4.ip,
                    broadcast: v4.broadcast,
                    prefix_len: v4.prefixlen,
                })
            }
            _ => None,
        })
        .collect()
}

/// Run the host announcer until the task is aborted.
/// `only_ip`: restrict announcements to the interface with this address.
pub async fn run_announcer(
    discovery_port: u16,
    beacon: Beacon,
    interval: Duration,
    only_ip: Option<Ipv4Addr>,
) -> NetResult<()> {
    let bind_ip = only_ip.unwrap_or(Ipv4Addr::UNSPECIFIED);
    let sock = UdpSocket::bind(SocketAddr::new(IpAddr::V4(bind_ip), 0)).await?;
    sock.set_broadcast(true)?;
    let payload = beacon.encode();
    let mut ticker = tokio::time::interval(interval);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut targets: Vec<SocketAddr> = Vec::new();
    let mut refresh = 0u32;
    loop {
        ticker.tick().await;
        if refresh == 0 {
            // Re-scan interfaces periodically: handles cable swaps and DHCP changes.
            targets = list_interfaces()
                .into_iter()
                .filter(|i| only_ip.is_none_or(|ip| ip == i.ip))
                .filter_map(|i| i.broadcast)
                .map(|b| SocketAddr::new(IpAddr::V4(b), discovery_port))
                .collect();
            if only_ip.is_none() {
                targets.push(SocketAddr::new(
                    IpAddr::V4(Ipv4Addr::BROADCAST),
                    discovery_port,
                ));
            }
            targets.dedup();
        }
        refresh = (refresh + 1) % 10;
        for t in &targets {
            // Best effort: an interface going away must not stop announcing on the others.
            if let Err(e) = sock.send_to(&payload, t).await {
                tracing::trace!(target = %t, error = %e, "beacon send failed");
            }
        }
    }
}

/// Client-side beacon listener.
pub struct DiscoveryListener {
    sock: UdpSocket,
    buf: Vec<u8>,
}

impl DiscoveryListener {
    pub async fn bind(port: u16) -> NetResult<Self> {
        let sock =
            UdpSocket::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port)).await?;
        sock.set_broadcast(true)?;
        Ok(Self {
            sock,
            buf: vec![0u8; 512],
        })
    }

    pub fn local_addr(&self) -> NetResult<SocketAddr> {
        Ok(self.sock.local_addr()?)
    }

    /// Next valid beacon; invalid datagrams are skipped.
    pub async fn recv(&mut self) -> NetResult<(Beacon, SocketAddr)> {
        loop {
            let (n, from) = self.sock.recv_from(&mut self.buf).await?;
            if let Some(b) = Beacon::decode(&self.buf[..n]) {
                return Ok((b, from));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn beacon() -> Beacon {
        Beacon {
            machine_id: [5; 16],
            tcp_port: 47800,
            fingerprint: [6; 32],
            name: "DESKTOP".into(),
        }
    }

    #[test]
    fn beacon_roundtrip_and_rejects_garbage() {
        let b = beacon();
        assert_eq!(Beacon::decode(&b.encode()), Some(b.clone()));
        let mut bad = b.encode();
        bad[0] = b'X';
        assert!(Beacon::decode(&bad).is_none());
        let mut trailing = b.encode();
        trailing.push(0);
        assert!(Beacon::decode(&trailing).is_none());
        assert!(Beacon::decode(&[]).is_none());
    }

    #[tokio::test]
    async fn listener_receives_unicast_beacon() {
        let mut l = DiscoveryListener::bind(0).await.unwrap();
        let port = l.local_addr().unwrap().port();
        let s = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        s.send_to(b"junk", ("127.0.0.1", port)).await.unwrap();
        s.send_to(&beacon().encode(), ("127.0.0.1", port))
            .await
            .unwrap();
        let (b, from) = tokio::time::timeout(Duration::from_secs(2), l.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(b, beacon());
        assert_eq!(from.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));
    }
}
