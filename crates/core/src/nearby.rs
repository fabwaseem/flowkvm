//! Nearby machines and the connection flow.
//!
//! Every machine announces itself and listens for the others, whatever its role. Connecting
//! two PCs never asks the user to pick "host" or "client": on the PC whose keyboard and mouse
//! will be shared, the user picks the other PC; that PC becomes the host and shows a one-time
//! code, the other PC is prompted (via an invite in the beacon) and becomes the client when
//! the user types the code. A PC can also ask another to share with it (a `Request` invite).

use flowkvm_networking::discovery::{
    Beacon, BeaconRole, DeviceKind, DiscoveryListener, InviteKind, BEACON_V1,
};
use flowkvm_security::{fingerprint_display, hex};
use parking_lot::Mutex;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A machine counts as online while its beacons keep arriving within this window.
pub const ONLINE_WINDOW: Duration = Duration::from_secs(5);
/// Entries older than this are dropped from the map.
const FORGET_AFTER: Duration = Duration::from_secs(300);
/// An invite is shown only while the sender keeps announcing it.
const INVITE_WINDOW: Duration = Duration::from_secs(4);
pub const INVITE_TTL: Duration = Duration::from_secs(120);

#[derive(Debug, Clone)]
pub struct Discovered {
    pub beacon: Beacon,
    /// Source address of the beacon with the announced TCP port.
    pub addr: SocketAddr,
    pub last_seen: Instant,
}

impl Discovered {
    pub fn online(&self) -> bool {
        self.last_seen.elapsed() < ONLINE_WINDOW
    }
}

pub type DiscoveredMap = Arc<Mutex<HashMap<[u8; 16], Discovered>>>;

/// The invite this machine is announcing.
#[derive(Debug, Clone, Copy)]
pub struct Outgoing {
    pub target: [u8; 16],
    pub kind: InviteKind,
    pub nonce: u32,
    pub expires: Instant,
}

#[derive(Default)]
pub struct InviteState {
    pub outgoing: Option<Outgoing>,
    /// (sender, nonce) pairs the user answered or dismissed.
    pub handled: HashSet<([u8; 16], u32)>,
    /// (sender, nonce) pairs already announced to the UI as an event.
    pub notified: HashSet<([u8; 16], u32)>,
}

impl InviteState {
    pub fn active_outgoing(&mut self) -> Option<Outgoing> {
        if self.outgoing.is_some_and(|o| Instant::now() >= o.expires) {
            self.outgoing = None;
        }
        self.outgoing
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct NearbyView {
    pub machine_id: String,
    pub name: String,
    pub address: String,
    pub fingerprint: String,
    pub role: BeaconRole,
    pub device: DeviceKind,
    /// The other machine's live session count.
    pub sessions: u8,
    pub online: bool,
    pub seen_secs_ago: u64,
    /// Paired with this machine (fingerprint matches what we pinned).
    pub paired: bool,
    /// In a live session with this machine right now.
    pub connected: bool,
    /// Runs FlowKVM 0.1 (cannot receive invites).
    pub legacy: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct InviteView {
    pub machine_id: String,
    pub name: String,
    pub device: DeviceKind,
    pub kind: InviteKind,
    pub nonce: u32,
    /// The sender is answering an invite this machine sent (so no extra prompt is needed).
    pub answers_ours: bool,
    /// Six digits also shown on the other PC; they match unless something impersonates it.
    pub security: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OutgoingView {
    pub machine_id: String,
    pub name: String,
    pub kind: InviteKind,
    pub expires_in_secs: u64,
    /// Six digits also shown on the other PC.
    pub security: String,
}

pub fn new_nonce() -> u32 {
    (uuid::Uuid::new_v4().as_u128() as u32) | 1
}

/// Invites addressed to `me` that are still being announced and not yet answered.
pub fn incoming_invites(
    map: &HashMap<[u8; 16], Discovered>,
    me: &[u8; 16],
    my_fp: &[u8; 32],
    st: &InviteState,
) -> Vec<InviteView> {
    map.values()
        .filter(|d| d.last_seen.elapsed() < INVITE_WINDOW)
        .filter_map(|d| {
            let inv = d.beacon.invite.filter(|i| i.kind != InviteKind::Decline)?;
            (inv.target == *me && !st.handled.contains(&(d.beacon.machine_id, inv.nonce))).then(
                || InviteView {
                    machine_id: hex(&d.beacon.machine_id),
                    name: d.beacon.name.clone(),
                    device: d.beacon.device,
                    kind: inv.kind,
                    nonce: inv.nonce,
                    answers_ours: st.outgoing.is_some_and(|o| {
                        o.target == d.beacon.machine_id
                            && o.kind == InviteKind::Request
                            && inv.kind == InviteKind::Offer
                    }),
                    security: flowkvm_security::security_number(my_fp, &d.beacon.fingerprint),
                },
            )
        })
        .collect()
}

pub fn nearby_views(
    map: &HashMap<[u8; 16], Discovered>,
    is_paired: impl Fn(&[u8; 16], &[u8; 32]) -> bool,
    is_connected: impl Fn(&[u8; 16]) -> bool,
) -> Vec<NearbyView> {
    let mut v: Vec<NearbyView> = map
        .values()
        .map(|d| NearbyView {
            machine_id: hex(&d.beacon.machine_id),
            name: d.beacon.name.clone(),
            address: d.addr.ip().to_string(),
            fingerprint: fingerprint_display(&d.beacon.fingerprint),
            role: d.beacon.role,
            device: d.beacon.device,
            sessions: d.beacon.sessions,
            online: d.online(),
            seen_secs_ago: d.last_seen.elapsed().as_secs(),
            paired: is_paired(&d.beacon.machine_id, &d.beacon.fingerprint),
            connected: is_connected(&d.beacon.machine_id),
            legacy: d.beacon.version == BEACON_V1,
        })
        .collect();
    v.sort_by_key(|a| a.name.to_lowercase());
    v
}

/// What the discovery listener reports for each beacon from another machine.
pub struct BeaconSeen {
    /// First beacon from this machine, or its role/name/address/invite changed.
    pub changed: bool,
    /// A new invite addressed to us (not announced before).
    pub new_invite: Option<(String, InviteKind, u32)>,
    pub machine_id: [u8; 16],
    pub fingerprint: [u8; 32],
    pub role: BeaconRole,
}

/// Merge one beacon into the map.
pub fn record_beacon(
    map: &DiscoveredMap,
    invites: &Mutex<InviteState>,
    me: &[u8; 16],
    beacon: Beacon,
    from: SocketAddr,
) -> Option<BeaconSeen> {
    if beacon.machine_id == *me {
        return None;
    }
    let addr = SocketAddr::new(from.ip(), beacon.tcp_port);
    let id = beacon.machine_id;
    let mut m = map.lock();
    // A host sends both formats; the v1 copy must not overwrite the richer v2 data.
    if beacon.version == BEACON_V1 {
        if let Some(d) = m.get_mut(&id) {
            if d.beacon.version != BEACON_V1 && d.online() {
                d.last_seen = Instant::now();
                return None;
            }
        }
    }
    let seen = BeaconSeen {
        changed: false,
        new_invite: None,
        machine_id: id,
        fingerprint: beacon.fingerprint,
        role: beacon.role,
    };
    let invite = beacon.invite.filter(|i| i.target == *me);
    let name = beacon.name.clone();
    let prev = m.insert(
        id,
        Discovered {
            beacon,
            addr,
            last_seen: Instant::now(),
        },
    );
    m.retain(|_, d| d.last_seen.elapsed() < FORGET_AFTER);
    drop(m);
    let changed = prev.as_ref().is_none_or(|p| {
        let n = &map.lock()[&id];
        !p.online()
            || p.addr != n.addr
            || p.beacon.role != n.beacon.role
            || p.beacon.name != n.beacon.name
            || p.beacon.sessions != n.beacon.sessions
            || p.beacon.invite != n.beacon.invite
    });
    let new_invite = invite.and_then(|i| {
        let mut st = invites.lock();
        let key = (id, i.nonce);
        (!st.handled.contains(&key) && st.notified.insert(key)).then_some((name, i.kind, i.nonce))
    });
    Some(BeaconSeen {
        changed,
        new_invite,
        ..seen
    })
}

/// Bind the discovery port, retrying while it is busy (e.g. right after a restart).
pub async fn bind_listener(port: u16) -> Result<DiscoveryListener, String> {
    let mut last = String::new();
    for _ in 0..10 {
        match DiscoveryListener::bind(port).await {
            Ok(l) => return Ok(l),
            Err(e) => last = e.to_string(),
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flowkvm_networking::discovery::{Invite, BEACON_V2};

    const ME: [u8; 16] = [1; 16];
    const OTHER: [u8; 16] = [2; 16];

    fn beacon(invite: Option<Invite>, version: u8) -> Beacon {
        Beacon {
            machine_id: OTHER,
            tcp_port: 47800,
            fingerprint: [3; 32],
            name: "DESK".into(),
            role: BeaconRole::Host,
            device: DeviceKind::Desktop,
            sessions: 0,
            invite,
            version,
        }
    }

    fn from() -> SocketAddr {
        "192.168.1.20:50000".parse().unwrap()
    }

    #[test]
    fn own_beacons_are_ignored() {
        let map = DiscoveredMap::default();
        let inv = Mutex::new(InviteState::default());
        let mut b = beacon(None, BEACON_V2);
        b.machine_id = ME;
        assert!(record_beacon(&map, &inv, &ME, b, from()).is_none());
        assert!(map.lock().is_empty());
    }

    #[test]
    fn invite_is_announced_once_and_hidden_after_answer() {
        let map = DiscoveredMap::default();
        let inv = Mutex::new(InviteState::default());
        let invite = Invite {
            target: ME,
            kind: InviteKind::Offer,
            nonce: 42,
        };
        let s = record_beacon(&map, &inv, &ME, beacon(Some(invite), BEACON_V2), from()).unwrap();
        assert!(s.changed);
        assert_eq!(s.new_invite.map(|x| x.1), Some(InviteKind::Offer));
        // Repeated beacons with the same invite: no new event, no change.
        let s = record_beacon(&map, &inv, &ME, beacon(Some(invite), BEACON_V2), from()).unwrap();
        assert!(s.new_invite.is_none());
        assert!(!s.changed);
        assert_eq!(map.lock()[&OTHER].addr.port(), 47800);
        assert_eq!(
            incoming_invites(&map.lock(), &ME, &[0; 32], &inv.lock()).len(),
            1
        );
        inv.lock().handled.insert((OTHER, 42));
        assert!(incoming_invites(&map.lock(), &ME, &[0; 32], &inv.lock()).is_empty());
    }

    #[test]
    fn invites_for_other_machines_are_not_shown() {
        let map = DiscoveredMap::default();
        let inv = Mutex::new(InviteState::default());
        let invite = Invite {
            target: [9; 16],
            kind: InviteKind::Offer,
            nonce: 7,
        };
        let s = record_beacon(&map, &inv, &ME, beacon(Some(invite), BEACON_V2), from()).unwrap();
        assert!(s.new_invite.is_none());
        assert!(incoming_invites(&map.lock(), &ME, &[0; 32], &inv.lock()).is_empty());
    }

    #[test]
    fn offer_answering_our_request_is_marked() {
        let map = DiscoveredMap::default();
        let inv = Mutex::new(InviteState::default());
        inv.lock().outgoing = Some(Outgoing {
            target: OTHER,
            kind: InviteKind::Request,
            nonce: 5,
            expires: Instant::now() + INVITE_TTL,
        });
        let invite = Invite {
            target: ME,
            kind: InviteKind::Offer,
            nonce: 6,
        };
        record_beacon(&map, &inv, &ME, beacon(Some(invite), BEACON_V2), from()).unwrap();
        let v = incoming_invites(&map.lock(), &ME, &[0; 32], &inv.lock());
        assert!(v[0].answers_ours);
    }

    #[test]
    fn v1_copy_does_not_overwrite_v2_data() {
        let map = DiscoveredMap::default();
        let inv = Mutex::new(InviteState::default());
        let mut b = beacon(None, BEACON_V2);
        b.device = DeviceKind::Laptop;
        record_beacon(&map, &inv, &ME, b, from()).unwrap();
        assert!(record_beacon(&map, &inv, &ME, beacon(None, BEACON_V1), from()).is_none());
        assert_eq!(map.lock()[&OTHER].beacon.device, DeviceKind::Laptop);
    }

    #[test]
    fn expired_outgoing_invite_is_dropped() {
        let mut st = InviteState {
            outgoing: Some(Outgoing {
                target: OTHER,
                kind: InviteKind::Offer,
                nonce: 1,
                expires: Instant::now() - Duration::from_secs(1),
            }),
            ..Default::default()
        };
        assert!(st.active_outgoing().is_none());
    }
}
