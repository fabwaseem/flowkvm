//! LAN discovery.
//!
//! Every machine broadcasts a small beacon once per second on every IPv4 interface (or only
//! the selected one) and listens for the others'. Clients use a host beacon's source address
//! and TCP port to connect; beacons also carry connection invites addressed to one machine.
//! Beacons are unauthenticated hints only: trust always comes from the pinned TLS certificate
//! and the one-time pairing code.

use crate::NetResult;
use flowkvm_protocol::{ByteReader, ByteWriter};
use serde::Serialize;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;
use tokio::net::UdpSocket;

const MAGIC: &[u8; 4] = b"FKVM";
/// v1: host-only beacon (FlowKVM 0.1). v2 adds role, device kind and connection invites.
pub const BEACON_V1: u8 = 1;
pub const BEACON_V2: u8 = 2;

/// What the announcing machine currently does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BeaconRole {
    /// Shares its keyboard and mouse; accepts connections on `tcp_port`.
    Host,
    /// Receives input from a host; does not accept connections.
    Client,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKind {
    #[default]
    Desktop,
    Laptop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InviteKind {
    /// "I will share my keyboard and mouse with you": the sender hosts and the target pairs
    /// with the code the sender shows.
    Offer,
    /// "Please share your keyboard and mouse with me": the target is asked to host.
    Request,
    /// Answer to the target's invite with this nonce: the user declined it.
    Decline,
}

/// A connection invite addressed to one machine. It only triggers a prompt: pairing still
/// needs the one-time code, so a spoofed invite cannot connect anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Invite {
    pub target: [u8; 16],
    pub kind: InviteKind,
    /// New for every invite, so one the user dismissed is not shown again.
    pub nonce: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Beacon {
    pub machine_id: [u8; 16],
    pub tcp_port: u16,
    pub fingerprint: [u8; 32],
    pub name: String,
    pub role: BeaconRole,
    pub device: DeviceKind,
    /// Live sessions of the sender (clients connected to a host; 1 for a connected client).
    pub sessions: u8,
    pub invite: Option<Invite>,
    /// Beacon format the sender used (1 = FlowKVM 0.1 host).
    pub version: u8,
}

impl Beacon {
    pub fn encode(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(128);
        let mut w = ByteWriter::new(&mut v);
        w.bytes(MAGIC);
        w.u8(BEACON_V2);
        w.bytes(&self.machine_id);
        w.u16(self.tcp_port);
        w.bytes(&self.fingerprint);
        w.str16(&self.name, 64);
        w.u8(match self.role {
            BeaconRole::Host => 1,
            BeaconRole::Client => 2,
        });
        w.u8(match self.device {
            DeviceKind::Desktop => 0,
            DeviceKind::Laptop => 1,
        });
        w.u8(self.sessions);
        match &self.invite {
            None => w.u8(0),
            Some(i) => {
                w.u8(match i.kind {
                    InviteKind::Offer => 1,
                    InviteKind::Request => 2,
                    InviteKind::Decline => 3,
                });
                w.bytes(&i.target);
                w.u32(i.nonce);
            }
        }
        v
    }

    /// The FlowKVM 0.1 format. Hosts still send it so older clients keep finding them.
    pub fn encode_v1(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(96);
        let mut w = ByteWriter::new(&mut v);
        w.bytes(MAGIC);
        w.u8(BEACON_V1);
        w.bytes(&self.machine_id);
        w.u16(self.tcp_port);
        w.bytes(&self.fingerprint);
        w.str16(&self.name, 64);
        v
    }

    pub fn decode(b: &[u8]) -> Option<Self> {
        let mut r = ByteReader::new(b);
        if &r.array::<4>().ok()? != MAGIC {
            return None;
        }
        let version = r.u8().ok()?;
        if version != BEACON_V1 && version != BEACON_V2 {
            return None;
        }
        let mut beacon = Beacon {
            machine_id: r.array().ok()?,
            tcp_port: r.u16().ok()?,
            fingerprint: r.array().ok()?,
            name: r.str16(64).ok()?,
            role: BeaconRole::Host,
            device: DeviceKind::Desktop,
            sessions: 0,
            invite: None,
            version,
        };
        if version == BEACON_V2 {
            beacon.role = match r.u8().ok()? {
                1 => BeaconRole::Host,
                2 => BeaconRole::Client,
                _ => return None,
            };
            beacon.device = match r.u8().ok()? {
                1 => DeviceKind::Laptop,
                _ => DeviceKind::Desktop,
            };
            beacon.sessions = r.u8().ok()?;
            beacon.invite = match r.u8().ok()? {
                0 => None,
                k @ (1..=3) => Some(Invite {
                    kind: match k {
                        1 => InviteKind::Offer,
                        2 => InviteKind::Request,
                        _ => InviteKind::Decline,
                    },
                    target: r.array().ok()?,
                    nonce: r.u32().ok()?,
                }),
                _ => return None,
            };
        }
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

/// Announce this machine until the task is aborted or the beacon sender is dropped.
/// The beacon is re-read on every tick and sent at once when it changes, so invites reach
/// the other PC without waiting for the next tick.
/// `only_ip`: restrict announcements to the interface with this address.
pub async fn run_announcer(
    discovery_port: u16,
    mut beacon: tokio::sync::watch::Receiver<Beacon>,
    interval: Duration,
    only_ip: Option<Ipv4Addr>,
) -> NetResult<()> {
    let bind_ip = only_ip.unwrap_or(Ipv4Addr::UNSPECIFIED);
    let sock = UdpSocket::bind(SocketAddr::new(IpAddr::V4(bind_ip), 0)).await?;
    sock.set_broadcast(true)?;
    let mut ticker = tokio::time::interval(interval);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut targets: Vec<SocketAddr> = Vec::new();
    let mut refresh = 0u32;
    loop {
        tokio::select! {
            _ = ticker.tick() => {}
            changed = beacon.changed() => {
                if changed.is_err() {
                    return Ok(());
                }
            }
        }
        if refresh == 0 || targets.is_empty() {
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
        let (v2, v1) = {
            let b = beacon.borrow_and_update();
            let v1 = (b.role == BeaconRole::Host).then(|| b.encode_v1());
            (b.encode(), v1)
        };
        for t in &targets {
            // Best effort: an interface going away must not stop announcing on the others.
            for payload in std::iter::once(&v2).chain(v1.as_ref()) {
                if let Err(e) = sock.send_to(payload, t).await {
                    tracing::trace!(target = %t, error = %e, "beacon send failed");
                }
            }
        }
    }
}

/// Beacon listener (every machine runs one).
pub struct DiscoveryListener {
    sock: UdpSocket,
    buf: Vec<u8>,
}

impl DiscoveryListener {
    pub async fn bind(port: u16) -> NetResult<Self> {
        let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), port);
        // Development only: lets two FlowKVM instances on one PC both receive beacons
        // (broadcasts reach every socket bound with SO_REUSEADDR).
        let sock = if std::env::var_os("FLOWKVM_SHARED_DISCOVERY").is_some() {
            let s = socket2::Socket::new(
                socket2::Domain::IPV4,
                socket2::Type::DGRAM,
                Some(socket2::Protocol::UDP),
            )?;
            s.set_reuse_address(true)?;
            s.bind(&addr.into())?;
            s.set_nonblocking(true)?;
            UdpSocket::from_std(s.into())?
        } else {
            UdpSocket::bind(addr).await?
        };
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
            role: BeaconRole::Client,
            device: DeviceKind::Laptop,
            sessions: 1,
            invite: Some(Invite {
                target: [9; 16],
                kind: InviteKind::Request,
                nonce: 77,
            }),
            version: BEACON_V2,
        }
    }

    #[test]
    fn beacon_roundtrip_and_rejects_garbage() {
        let b = beacon();
        assert_eq!(Beacon::decode(&b.encode()), Some(b.clone()));
        let mut no_invite = b.clone();
        no_invite.invite = None;
        assert_eq!(Beacon::decode(&no_invite.encode()), Some(no_invite));
        let mut bad = b.encode();
        bad[0] = b'X';
        assert!(Beacon::decode(&bad).is_none());
        let mut trailing = b.encode();
        trailing.push(0);
        assert!(Beacon::decode(&trailing).is_none());
        assert!(Beacon::decode(&[]).is_none());
    }

    #[test]
    fn v1_beacons_decode_as_hosts() {
        let b = beacon();
        let old = Beacon::decode(&b.encode_v1()).unwrap();
        assert_eq!(old.role, BeaconRole::Host);
        assert_eq!(old.version, BEACON_V1);
        assert_eq!(old.invite, None);
        assert_eq!(old.name, b.name);
        assert_eq!(old.machine_id, b.machine_id);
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
