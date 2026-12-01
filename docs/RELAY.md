# Relay: PCs on different networks

FlowKVM normally connects PCs directly on the same network. When your PCs are on different
networks (home and office, a laptop on mobile data), they usually can't reach each other:
routers don't accept incoming connections. A **relay** solves that. Both PCs connect *out* to
the relay, and it joins the two connections.

## What the relay can and can't see

The relay only passes bytes along. The two PCs still run their own TLS 1.3 handshake through
it, with the certificates they pinned when they were first connected. The relay therefore:

- can't read keystrokes, clipboard contents or files (it only sees encrypted bytes);
- can't change them without the PCs noticing;
- can't connect itself or anyone else to your PCs: a stranger joined in would fail the
  certificate check.

PCs find each other at the relay through a **room**, a SHA-256 of both PCs' certificate
fingerprints. Only those two PCs know both fingerprints, so nobody else can name the room.

## Set it up

1. Connect the two PCs once on the same network (or by address), so they are paired.
2. On **both** PCs: Settings → Network → PCs on other networks → **Relay server**: enter the
   relay's address (for example `relay.example.com`, or `relay.example.com:5000` for another
   port). Add the token if the relay asks for one.

The PC that is controlled uses the relay when it can't find the other PC on its own network.
On the same network, PCs keep connecting directly.

## Run your own relay

The relay is a small program, `flowkvm-relay`. It needs very little: any small server or VPS
with a public address and one open TCP port (47900 by default).

```sh
# From the source code
cargo build --release -p flowkvm-relay
./target/release/flowkvm-relay --token "a-long-random-secret"

# Or with Docker (from the repository root)
docker build -f apps/relay/Dockerfile -t flowkvm-relay .
docker run -d --restart unless-stopped -p 47900:47900 \
  -e FLOWKVM_RELAY_TOKEN="a-long-random-secret" flowkvm-relay
```

Options:

| Option | Default | Meaning |
| --- | --- | --- |
| `--listen ADDR:PORT` | `0.0.0.0:47900` | Where it listens |
| `--token SECRET` | none | Required from every PC (also `FLOWKVM_RELAY_TOKEN`). Without a token anyone who finds the relay can use it to pass their own traffic. |
| `--max-wait-minutes N` | 15 | How long a PC may wait for its partner before reconnecting |

Each PC keeps two connections waiting per paired PC (one for keyboard and mouse, one for
pictures and files); a PC reconnects them every few minutes.

## Protocol

Text lines, then raw bytes:

```text
PC    → relay  FLOWKVM-RELAY 1 <room: 64 hex> <purpose: main|xfer> <host|client> <token or ->\n
relay → PC     WAIT\n            registered; waiting for the other PC
relay → PC     PING\n            every 25 s while waiting
relay → PC     GO\n              joined: everything after this line is the other PC's bytes
relay → PC     ERR <reason>\n    refused (wrong token, malformed request, too many waiting)
```

The source is in `crates/networking/src/relay.rs` (client and server) and `apps/relay`.

## Latency

Every keystroke and mouse move goes through the relay, so the delay is the round trip from
each PC to the relay. Pick a relay close to both PCs. A private network such as Tailscale or
ZeroTier, when it can connect the PCs directly, is usually faster: enter the other PC's name
under Advanced network settings → Address of the other PC instead.
