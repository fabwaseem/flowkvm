//! End to end on one PC: two engines find each other, connect, swap host and client in one
//! click, reconnect, and a deliberate disconnect shows as "disconnected" on the other side.
//!
//! Uses real sockets and LAN broadcast discovery, so it is ignored by default (CI networks
//! vary). Run with: cargo test -p flowkvm-core --test swap -- --ignored

use flowkvm_core::platform::FakePlatform;
use flowkvm_core::{Engine, EngineOptions};
use flowkvm_protocol::{MonitorInfo, Role};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn engine(name: &str, port: u16, discovery: u16) -> Engine {
    let home: PathBuf =
        std::env::temp_dir().join(format!("flowkvm-swap-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("config.toml"),
        format!(
            "machine_name = \"{name}\"\n[network]\nport = {port}\ndiscovery_port = {discovery}\n[app]\nauto_check_updates = false\n"
        ),
    )
    .unwrap();
    let mon = MonitorInfo {
        id: "M".into(),
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
        dpi: 96,
        primary: true,
    };
    Engine::start(EngineOptions {
        home,
        platform: Arc::new(FakePlatform::new(vec![mon])),
    })
    .unwrap()
}

fn wait(what: &str, secs: u64, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("timed out waiting for {what}");
}

#[test]
#[ignore = "uses real sockets and LAN broadcast"]
fn connect_swap_reconnect_and_disconnect() {
    std::env::set_var("FLOWKVM_SHARED_DISCOVERY", "1");
    let a = engine("SWAP-A", 47930, 47931);
    let b = engine("SWAP-B", 47932, 47931);
    let id = |e: &Engine| e.status().machine_id;
    let (ida, idb) = (id(&a), id(&b));

    wait("A to see B", 20, || {
        a.status()
            .nearby
            .iter()
            .any(|n| n.machine_id == idb && n.online)
    });
    // A shares its keyboard and mouse with B.
    a.connect_device(&idb, true).unwrap();
    wait("B to get the invite", 20, || {
        b.status().invites.iter().any(|i| i.machine_id == ida)
    });
    b.accept_invite(&ida).unwrap();
    wait("A host / B client connected", 30, || {
        let (sa, sb) = (a.status(), b.status());
        sa.role == Role::Host
            && sb.role == Role::Client
            && sa
                .sessions
                .iter()
                .any(|s| s.machine_id == idb && s.can_swap)
            && sb.sessions.iter().any(|s| s.machine_id == ida)
    });

    // One click on A: B's keyboard and mouse now control A.
    a.reverse_connection().unwrap();
    wait("roles swapped and reconnected", 40, || {
        let (sa, sb) = (a.status(), b.status());
        sa.role == Role::Client
            && sb.role == Role::Host
            && sa.sessions.iter().any(|s| s.machine_id == idb)
            && sb.sessions.iter().any(|s| s.machine_id == ida)
    });
    let peer_role = |e: &Engine, other: &str| {
        e.status()
            .peers
            .iter()
            .find(|p| p.machine_id == other)
            .map(|p| p.role)
    };
    assert_eq!(peer_role(&a, &idb), Some(Role::Host));
    assert_eq!(peer_role(&b, &ida), Some(Role::Client));

    // And back, started this time from the PC being controlled (A): both ways work, and the
    // pairing survives (a refused reconnect during the swap must not unpair).
    a.reverse_connection().unwrap();
    wait("swapped back from the controlled PC", 40, || {
        let (sa, sb) = (a.status(), b.status());
        sa.role == Role::Host
            && sb.role == Role::Client
            && sa.sessions.iter().any(|s| s.machine_id == idb)
            && sb.sessions.iter().any(|s| s.machine_id == ida)
    });
    assert_eq!(peer_role(&a, &idb), Some(Role::Client));
    assert_eq!(peer_role(&b, &ida), Some(Role::Host));

    // Disconnecting on the client (B) shows as disconnected on the host (A), and B stays off.
    b.disconnect();
    wait("A to show B as disconnected", 10, || {
        let s = a.status();
        s.sessions.is_empty() && s.disconnected_peers.contains(&idb)
    });
    std::thread::sleep(Duration::from_secs(3));
    assert!(
        a.status().sessions.is_empty(),
        "B must not reconnect by itself"
    );

    // Reconnecting clears it.
    b.reconnect();
    wait("reconnected", 20, || {
        let s = a.status();
        s.sessions.iter().any(|x| x.machine_id == idb) && !s.disconnected_peers.contains(&idb)
    });
    a.stop();
    b.stop();
}
