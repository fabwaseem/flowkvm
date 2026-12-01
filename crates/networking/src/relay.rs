//! Relay for PCs on different networks (home and office, behind routers that don't accept
//! incoming connections).
//!
//! Both PCs connect *out* to a relay server and name the same room; the relay joins the two
//! connections and copies bytes between them. The PCs then run their normal TLS handshake
//! over the joined stream, so the relay only ever sees encrypted bytes: it can't read or
//! change anything, and a relay that joins the wrong PCs fails their certificate check.
//!
//! The room is derived from both PCs' certificate fingerprints (see
//! [`flowkvm_security::relay_room`]), so only the two paired PCs know it. A relay can also
//! require a token, to keep strangers from using it.
//!
//! Wire protocol (text lines, then raw bytes):
//!
//! ```text
//! PC    → relay  FLOWKVM-RELAY 1 <room: 64 hex> <purpose: main|xfer> <host|client> <token or ->\n
//! relay → PC     WAIT\n            registered; waiting for the other PC
//! relay → PC     PING\n            every 25 s while waiting (keeps routers from dropping it)
//! relay → PC     GO\n              joined: everything after this line is the other PC's bytes
//! relay → PC     ERR <reason>\n    refused (bad token, malformed, too many waiting)
//! ```

use crate::{NetError, NetResult};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{oneshot, Mutex};

/// Default relay port.
pub const RELAY_PORT: u16 = 47900;
const MAGIC: &str = "FLOWKVM-RELAY 1";
const PING_EVERY: Duration = Duration::from_secs(25);

/// Which side of the pair a connection is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RelayRole {
    Host,
    Client,
}

impl RelayRole {
    fn as_str(self) -> &'static str {
        match self {
            RelayRole::Host => "host",
            RelayRole::Client => "client",
        }
    }
    fn other(self) -> Self {
        match self {
            RelayRole::Host => RelayRole::Client,
            RelayRole::Client => RelayRole::Host,
        }
    }
}

/// "relay.example.com", "relay.example.com:5000", "10.0.0.2:47900" → socket address.
pub async fn resolve(relay: &str) -> NetResult<SocketAddr> {
    let relay = relay.trim();
    let with_port = match relay.rsplit_once(':') {
        Some((_, p)) if p.parse::<u16>().is_ok() && !relay.ends_with(']') => relay.to_string(),
        _ => format!("{relay}:{RELAY_PORT}"),
    };
    tokio::net::lookup_host(with_port)
        .await?
        .next()
        .ok_or_else(|| NetError::Other(format!("can't find the relay {relay}")))
}

/// Read one line (up to 256 bytes) without reading past it.
async fn read_line(s: &mut TcpStream) -> NetResult<String> {
    let mut line = Vec::with_capacity(32);
    let mut b = [0u8; 1];
    loop {
        let n = s.read(&mut b).await?;
        if n == 0 {
            return Err(NetError::Other("the relay closed the connection".into()));
        }
        if b[0] == b'\n' {
            break;
        }
        line.push(b[0]);
        if line.len() > 256 {
            return Err(NetError::Other("bad answer from the relay".into()));
        }
    }
    Ok(String::from_utf8_lossy(&line).trim().to_string())
}

/// Connect to the relay and wait until the other PC joins (at most `wait`). Returns the joined
/// stream, ready for the TLS handshake.
pub async fn relay_connect(
    relay: &str,
    room: &str,
    purpose: &str,
    role: RelayRole,
    token: &str,
    wait: Duration,
) -> NetResult<TcpStream> {
    let addr = resolve(relay).await?;
    let mut s = tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(addr))
        .await
        .map_err(|_| NetError::Timeout)??;
    let _ = s.set_nodelay(true);
    let token = if token.trim().is_empty() {
        "-"
    } else {
        token.trim()
    };
    s.write_all(format!("{MAGIC} {room} {purpose} {} {token}\n", role.as_str()).as_bytes())
        .await?;
    let joined = async {
        loop {
            let line = read_line(&mut s).await?;
            match line.split_once(' ').map(|(a, _)| a).unwrap_or(&line) {
                "WAIT" | "PING" => continue,
                "GO" => return Ok(()),
                "ERR" => {
                    return Err(NetError::Other(format!(
                        "the relay refused: {}",
                        line.trim_start_matches("ERR").trim()
                    )))
                }
                _ => return Err(NetError::Other("bad answer from the relay".into())),
            }
        }
    };
    tokio::time::timeout(wait, joined)
        .await
        .map_err(|_| NetError::Timeout)??;
    Ok(s)
}

/* ───────────────────────────── server ───────────────────────────── */

/// Relay server settings.
#[derive(Debug, Clone)]
pub struct RelayOptions {
    /// Required token ("" = anyone may use it).
    pub token: String,
    /// Most connections waiting at once from one address.
    pub max_waiting_per_ip: usize,
    /// Longest a connection may wait for its partner.
    pub max_wait: Duration,
}

impl Default for RelayOptions {
    fn default() -> Self {
        Self {
            token: String::new(),
            max_waiting_per_ip: 32,
            max_wait: Duration::from_secs(15 * 60),
        }
    }
}

type Key = (String, String); // (room, purpose)

/// A connection waiting for its partner: hand it the partner's stream through `tx`.
struct Waiting {
    role: RelayRole,
    ip: IpAddr,
    tx: oneshot::Sender<TcpStream>,
}

#[derive(Default)]
struct State {
    waiting: HashMap<(Key, RelayRole), Waiting>,
}

/// Run a relay on `listener` until the task is dropped.
pub async fn serve(listener: TcpListener, opts: RelayOptions) {
    let state = Arc::new(Mutex::new(State::default()));
    let opts = Arc::new(opts);
    loop {
        let Ok((s, peer)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(50)).await;
            continue;
        };
        let _ = s.set_nodelay(true);
        let (state, opts) = (state.clone(), opts.clone());
        tokio::spawn(async move {
            if let Err(e) = handle(s, peer.ip(), state, opts).await {
                tracing::debug!(%peer, error = %e, "relay connection ended");
            }
        });
    }
}

fn valid_room(r: &str) -> bool {
    r.len() == 64 && r.bytes().all(|b| b.is_ascii_hexdigit())
}

async fn handle(
    mut s: TcpStream,
    ip: IpAddr,
    state: Arc<Mutex<State>>,
    opts: Arc<RelayOptions>,
) -> NetResult<()> {
    let line = tokio::time::timeout(Duration::from_secs(10), read_line(&mut s))
        .await
        .map_err(|_| NetError::Timeout)??;
    let rest = line
        .strip_prefix(MAGIC)
        .map(str::trim)
        .ok_or_else(|| NetError::Other("not a FlowKVM relay request".into()));
    let rest = match rest {
        Ok(r) => r,
        Err(e) => {
            let _ = s.write_all(b"ERR unknown request\n").await;
            return Err(e);
        }
    };
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let [room, purpose, role, token] = parts[..] else {
        s.write_all(b"ERR malformed request\n").await?;
        return Ok(());
    };
    let role = match role {
        "host" => RelayRole::Host,
        "client" => RelayRole::Client,
        _ => {
            s.write_all(b"ERR malformed request\n").await?;
            return Ok(());
        }
    };
    if !valid_room(room) || !matches!(purpose, "main" | "xfer") {
        s.write_all(b"ERR malformed request\n").await?;
        return Ok(());
    }
    if !opts.token.is_empty() && token != opts.token {
        s.write_all(b"ERR wrong token\n").await?;
        return Ok(());
    }
    let key: Key = (room.to_ascii_lowercase(), purpose.to_string());

    // The other side already waiting: hand this connection to it (it tells both to go and
    // copies between them). If it gave up a moment ago, wait like a first arrival.
    loop {
        let partner = {
            let mut st = state.lock().await;
            st.waiting.remove(&(key.clone(), role.other()))
        };
        let Some(w) = partner else { break };
        debug_assert_eq!(w.role, role.other());
        match w.tx.send(s) {
            Ok(()) => return Ok(()),
            Err(back) => s = back,
        }
    }

    // Wait for the other side (replacing an older wait of the same side: a PC reconnecting).
    let (tx, rx) = oneshot::channel::<TcpStream>();
    {
        let mut st = state.lock().await;
        let from_ip = st.waiting.values().filter(|w| w.ip == ip).count();
        if from_ip >= opts.max_waiting_per_ip {
            drop(st);
            s.write_all(b"ERR too many connections waiting\n").await?;
            return Ok(());
        }
        st.waiting
            .insert((key.clone(), role), Waiting { role, ip, tx });
    }
    s.write_all(b"WAIT\n").await?;
    let mut rx = rx;
    let deadline = tokio::time::Instant::now() + opts.max_wait;
    let mut ping = tokio::time::interval(PING_EVERY);
    ping.tick().await;
    let mut probe = [0u8; 1];
    let other = loop {
        tokio::select! {
            r = &mut rx => match r {
                Ok(other) => break Some(other),
                Err(_) => break None, // replaced by a newer wait of the same PC
            },
            _ = ping.tick() => {
                if s.write_all(b"PING\n").await.is_err() {
                    break None;
                }
            }
            // A waiting PC sends nothing: any read result means it went away.
            _ = s.read(&mut probe) => break None,
            _ = tokio::time::sleep_until(deadline) => break None,
        }
    };
    let Some(mut other) = other else {
        // Still registered (gone or timed out): remove our own entry only.
        let mut st = state.lock().await;
        if st
            .waiting
            .get(&(key.clone(), role))
            .is_some_and(|w| w.tx.is_closed())
        {
            st.waiting.remove(&(key, role));
        }
        return Ok(());
    };
    s.write_all(b"GO\n").await?;
    other.write_all(b"GO\n").await?;
    let _ = tokio::io::copy_bidirectional(&mut s, &mut other).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn relay(opts: RelayOptions) -> String {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(serve(l, opts));
        addr.to_string()
    }

    const ROOM: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

    #[tokio::test]
    async fn joins_host_and_client_and_copies_both_ways() {
        let r = relay(RelayOptions::default()).await;
        let r2 = r.clone();
        let host = tokio::spawn(async move {
            relay_connect(
                &r2,
                ROOM,
                "main",
                RelayRole::Host,
                "",
                Duration::from_secs(5),
            )
            .await
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
        let mut c = relay_connect(
            &r,
            ROOM,
            "main",
            RelayRole::Client,
            "",
            Duration::from_secs(5),
        )
        .await
        .unwrap();
        let mut h = host.await.unwrap().unwrap();
        c.write_all(b"hello host").await.unwrap();
        let mut buf = [0u8; 10];
        h.read_exact(&mut buf).await.unwrap();
        assert_eq!(&buf, b"hello host");
        h.write_all(b"hi").await.unwrap();
        let mut buf = [0u8; 2];
        c.read_exact(&mut buf).await.unwrap();
        assert_eq!(&buf, b"hi");
    }

    #[tokio::test]
    async fn rooms_and_purposes_are_kept_apart() {
        let r = relay(RelayOptions::default()).await;
        let r2 = r.clone();
        let host = tokio::spawn(async move {
            relay_connect(
                &r2,
                ROOM,
                "xfer",
                RelayRole::Host,
                "",
                Duration::from_millis(600),
            )
            .await
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
        // Same room, other purpose: no partner.
        let c = relay_connect(
            &r,
            ROOM,
            "main",
            RelayRole::Client,
            "",
            Duration::from_millis(300),
        )
        .await;
        assert!(c.is_err());
        assert!(host.await.unwrap().is_err());
    }

    #[tokio::test]
    async fn a_token_keeps_strangers_out() {
        let r = relay(RelayOptions {
            token: "secret".into(),
            ..Default::default()
        })
        .await;
        let e = relay_connect(
            &r,
            ROOM,
            "main",
            RelayRole::Host,
            "nope",
            Duration::from_secs(2),
        )
        .await
        .unwrap_err();
        assert!(e.to_string().contains("wrong token"), "{e}");
    }

    #[tokio::test]
    async fn malformed_rooms_are_refused() {
        let r = relay(RelayOptions::default()).await;
        let e = relay_connect(
            &r,
            "short",
            "main",
            RelayRole::Host,
            "",
            Duration::from_secs(2),
        )
        .await
        .unwrap_err();
        assert!(e.to_string().contains("malformed"), "{e}");
    }
}
