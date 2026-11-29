# FlowKVM Architecture

FlowKVM shares one physical keyboard and mouse (attached to the **host / director**) with one or
more **clients / receivers** over a LAN. Only input events travel over the wire. There is no video.

```
 ┌───────────────────────── HOST (main PC) ─────────────────────────┐        ┌──────────── CLIENT (laptop) ────────────┐
 │                                                                   │        │                                          │
 │  HW mouse/kbd ─► Windows ─► WH_MOUSE_LL / WH_KEYBOARD_LL          │        │                                          │
 │                              │  (hook thread, message pump)       │        │                                          │
 │                              ▼                                    │        │                                          │
 │                      Router (owns layout, owner state)            │  TLS   │  Reader task ─► validate (session, seq)  │
 │              local? ─► CallNextHookEx (pass through)              │  1.3   │                 │                        │
 │              remote? ─► return 1 (suppress) + try_send ──────┐    │  TCP   │                 ▼ bounded channel        │
 │                                                              ▼    │ ─────► │  Injector thread (owns RemoteInputState) │
 │                                 bounded mpsc ─► Session writer ───┼────────┼─►  SendInput                             │
 │                                                  (tokio task)     │        │    watchdog: no traffic ⇒ release all     │
 │  Heartbeat / topology / clipboard ◄─── Session reader ◄───────────┼────────┼── HEARTBEAT_ACK, SCREEN_TOPOLOGY, CLIP  │
 │                                                                   │        │                                          │
 │  Tauri UI ◄─ commands/events ─► Engine handle (status snapshots)  │        │  Tauri UI ◄─► Engine handle              │
 └───────────────────────────────────────────────────────────────────┘        └──────────────────────────────────────────┘
```

## Crates

| crate | portable | responsibility |
|---|---|---|
| `flowkvm-protocol` | yes | Versioned binary framing, message types, encode/decode, size limits. No I/O. |
| `flowkvm-state` | yes | Authoritative remote input state (pressed keys/buttons), session + sequence validation, snapshots, release-all planning. |
| `flowkvm-screen-layout` | yes | Monitor topology model, world layout, edge detection, coordinate mapping, remote cursor model. |
| `flowkvm-diagnostics` | yes | Lock-free rolling latency windows (p50/p95/p99), counters. |
| `flowkvm-security` | yes | Device identity (self-signed cert), SPAKE2 pairing, HMAC authentication, rustls TLS 1.3 configs. |
| `flowkvm-networking` | yes | Framed async I/O over any `AsyncRead/AsyncWrite`, TCP+TLS transport, backoff, LAN discovery. |
| `flowkvm-input-windows` | Windows | Low-level hooks, `SendInput`, monitor enumeration, DPI, clipboard, machine info, process stats. |
| `flowkvm-core` | mostly | Engine: config (TOML), roles, host router, client receiver, connection state machine, public `EngineHandle`. |
| `apps/desktop/src-tauri` | Windows | Tauri 2 shell: tray, window, commands → `EngineHandle`. |
| `apps/headless` (`flowkvmd`) | Windows | Engine without UI (testing, future Windows service). |
| `tools/benchmark`, `tools/protocol-test` | yes | Latency/throughput benchmarks, synthetic stress generator, protocol fuzz/compat checks. |

Platform-specific code lives only in `flowkvm-input-windows` (and `cfg(windows)` glue in core).
Everything else compiles and is unit-tested on any OS.

## Thread ownership

| thread | owner of | must never |
|---|---|---|
| **hook thread** (`flowkvm-hook`, host) | the LL hooks, `Router` (layout snapshot, control owner, remote cursor model, local key ownership table) | block, allocate per event, lock contended mutexes, log, touch disk/network |
| **system-events thread** (`flowkvm-sys`) | hidden top-level window: `WM_DISPLAYCHANGE`, `WM_POWERBROADCAST`, `WM_CLIPBOARDUPDATE` | run on the hook thread (clipboard reads can be slow) |
| **tokio runtime** (`flowkvm-net`, 2 workers) | listener, discovery, per-session reader/writer tasks, heartbeats, reconnect | call `SendInput` or wait on the hook thread |
| **injector thread** (`flowkvm-inject`, client) | `RemoteInputState`, `SendInput`, watchdog | depend on the network task to release keys |
| **Tauri / WebView** | UI only | sit in the input path; the engine keeps running when the window closes |

Cross-thread communication:

* hook → network: bounded `tokio::sync::mpsc` (`try_send`, never awaits). Capacity 4096.
* network/UI → hook: `crossbeam` command channel + `PostThreadMessageW(WM_APP)` to wake the pump.
* network → injector: bounded `crossbeam` channel; the injector's `recv_timeout` *is* the watchdog.
* engine → UI: status snapshots polled at 4 Hz plus `tokio::sync::broadcast` events.

## Data flow (host, remote control active)

1. Windows calls the LL mouse hook on the hook thread with `MSLLHOOKSTRUCT`.
2. Events carrying `LLMHF_INJECTED` pass straight through (prevents re-capturing our own and others' synthetic input).
3. The router computes the delta from the **park point** (the host cursor is held still in the middle of the primary monitor while remote), advances the remote cursor model, and either
   * moves within the client's monitors → enqueue `MouseMove{absolute x,y}`, or
   * crosses a linked edge → switch owner (back to host or to another client).
4. The hook returns `1` to suppress the event locally. Total hook work is O(monitors), no allocation.
5. The session writer drains the queue in batches (`try_recv` until empty), encodes all frames into one buffer, writes once and flushes. No timers, no Nagle (`TCP_NODELAY`).
6. Client reader validates header, session id, sequence and payload, then forwards to the injector thread, which updates `RemoteInputState` and calls `SendInput`.

### Mouse coordinates

All coordinates are **physical pixels** (the process is Per-Monitor-DPI-Aware v2). Each machine's
monitors are kept in that machine's own virtual-desktop coordinates (which may be negative). The
layout places each machine in a shared **world** space with an offset; the host's offset is (0,0).

* Host local mode: Windows clamps the cursor, so a transition fires when the cursor sits on the outer
  pixel of a monitor side that has a *link* (another machine's monitor overlapping that edge in world
  space) and is not moving away from it, outside the corner dead zone, after the cooldown.
* Remote mode: the host owns an *unclamped* model of the remote cursor. Motion is applied per axis.
  If the new point leaves all of the client's monitors through a linked edge, control transfers;
  otherwise it is clamped to the monitor it was on (gaps between monitors behave like walls).
* Position is preserved through world space: the exit point is projected into the target monitor and
  placed 1 px inside the entry edge.
* Clients receive **absolute** positions by default (no double acceleration; host pointer settings
  apply). `mouse_mode = "relative"` sends deltas for games that read raw relative input.

### Keyboard

Keys are captured with scan code + extended flag and injected with `KEYEVENTF_SCANCODE` (the client's
layout decides the character, exactly like a physical keyboard). Keys without a scan code fall back to
virtual-key injection. Autorepeat flows naturally from the host's repeated key-down events.

**Ownership-at-press:** the router remembers which machine received each key-down / button-down. The
matching key-up goes to the same machine even if control moved in between, so neither side can be left
with a stuck key from a switch. Switching away while a mouse button is held is blocked by default
(`lock_while_button_held`).

## Control owner state machine (host)

```
            edge crossing (link, cooldown ok, no button held)
   ┌───────┐ ─────────────────────────────────────────────► ┌────────────────┐
   │ Local │                                                │ Remote(client) │
   └───────┘ ◄───────────────────────────────────────────── └────────────────┘
       ▲      edge crossing back │ emergency hotkey │ session lost │ queue overflow │ sharing disabled
       └─────────────────────────┴──────────────────┴──────────────┴────────────────┘
```

Every transition into `Local` restores the host cursor and sends `RELEASE_ALL` (best effort) to the
client that lost control. A hard loss (disconnect) needs nothing from the host: the client releases on
its own.

## Connection state machine

`Disconnected → Discovering → Connecting → (Pairing) → Connected → Reconnecting → …`, plus `Error`
(terminal until configuration changes, e.g. certificate mismatch).

* Every machine **announces itself** once a second (UDP 47801 broadcast) and listens for the others,
  whatever its role, so the UI can list nearby PCs. Beacons (v2) carry machine id, name, TCP port,
  certificate fingerprint, role, device kind (desktop/laptop), live session count and at most one
  **connection invite** addressed to one machine. Hosts also send the v1 beacon so FlowKVM 0.1
  clients keep finding them. Beacons are unauthenticated hints; trust comes from TLS certificate
  pinning (see below).
* **Roles are assigned by the connect flow** (`crates/core/src/nearby.rs`): the PC whose keyboard is
  shared becomes the host and announces an `Offer` invite; the target asks its user to **Accept**,
  switches itself to client and pairs. A PC can instead announce a `Request` ("share yours with
  me"); the target asks its user to **Allow**, becomes host and offers back, and the requesting PC
  accepts that offer automatically. Declining answers with a `Decline` invite carrying the
  declined nonce, so the inviting PC shows it at once. Role switches restart the role service only;
  discovery keeps running.
* **One-click pairing security.** Nobody types a code: both PCs derive the SPAKE2 password from the
  invite nonce and both certificate fingerprints (`derive_pairing_code`). That value is public, so
  it is not what protects the pairing. The host's pairing window accepts only the TLS certificate of
  the invited PC, and the client accepts only the certificate the inviting host announced; TLS
  proves possession of those keys. The remaining risk is a forged beacon on the LAN posing as one
  of the PCs; both dialogs therefore show the same six-digit security number
  (`security_number(fp_a, fp_b)`), which differs for any other certificate. Manual pairing
  (Devices → Advanced) still uses a random typed code for networks without discovery.
* **Add a PC** (`apps/desktop/src-tauri/src/share.rs`): while that dialog is open, the desktop app
  serves a download page and the installer on TCP 47802 (GET only, three fixed paths, closes with
  the dialog or after 30 idle minutes). The installer is the copy the NSIS installer leaves next to
  the app; development builds download the signed release once and verify its minisign signature
  with the updater key. The dialog follows the download by client IP and offers **Connect** when
  that PC's beacon appears.
* **Shared clipboard** (`crates/core/src/transfer.rs`): text rides on the input session; pictures
  (PNG + bitmap) and Explorer file lists use a second, separately authenticated TLS connection per
  peer, so input latency never waits behind a file. Received files land in
  `%TEMP%\FlowKVM\Received\<id>` (newest 5 kept, older than a day deleted) and the clipboard then
  points at them, so Ctrl+V in Explorer copies them where the user pastes.
* The **host listens** (TCP 47800). The **client connects out**: the client never exposes a
  listening socket, so there is no inbound path to the injector.
* Handshake: TLS 1.3 (mutual, self-signed certs) → `HELLO` both ways → if the peer certificate
  fingerprint is paired: `AUTHENTICATE` both ways (HMAC over nonces, fingerprints, session id);
  otherwise `PAIR_*` (SPAKE2) if the host is in pairing mode, else `ERROR` + close.
* Heartbeat every 250 ms from host; client replies `HEARTBEAT_ACK` with its injection statistics.
  Either side declares the link dead after 2 s of silence and tears down only that session.
* Client reconnect: exponential backoff 100 ms → 5 s with ±25 % jitter; a discovery beacon from the
  paired host resets the backoff and triggers an immediate attempt. A connected client does not reconnect.
* Duplicate connections: a newer authenticated session from the same machine id replaces the older one
  (the old session is closed, its keys released by the client on session change).

## Input state machine (client)

```
 Idle ──AUTH ok(session S)──► Active(S) ──frame(S, seq>last)──► Active(S)  (apply + track)
   ▲                            │  frame(S', …) or seq<=last ──► reject (counted, not applied)
   │                            │  RELEASE_ALL / snapshot diff ─► release tracked keys/buttons
   └── release_all ◄────────────┴── disconnect │ watchdog timeout │ new session │ shutdown
```

`RemoteInputState` tracks 512 scan-code slots (scan | extended<<8), 256 VK-only slots and 5 mouse
buttons. Release-all generates key-up/button-up for exactly the tracked set. The host sends an
`INPUT_STATE_SNAPSHOT` once per second while it owns any remote key/button; the client releases anything
it holds that the snapshot doesn't list (it never presses from a snapshot).

## Safety and recovery

| failure | behaviour |
|---|---|
| cable pulled / router reboot | heartbeats stop → client watchdog (1.5 s) releases everything; host returns control to local after 2 s silence; client reconnects with backoff |
| host app crash | TCP reset/EOF → client releases immediately; watchdog covers the silent case |
| client crash | host session error → owner returns to local immediately |
| sleep / resume | sessions time out; `WM_POWERBROADCAST` resume triggers hook re-install and immediate reconnect |
| hook silently removed by Windows (timeout) | hook thread health timer compares `GetLastInputInfo` with last hook event and reinstalls |
| network congestion, queue full | moves are coalesced; a critical event that cannot be queued aborts remote control (local + release) instead of dropping a key-up |
| monitor topology change | `WM_DISPLAYCHANGE` → re-enumerate → new layout snapshot to the router; clients re-send `SCREEN_TOPOLOGY` |
| stale events from an older session | rejected by session id; new session starts with release-all |
| emergency | hotkey (default Ctrl+Alt+Shift+F12) handled inside the keyboard hook → immediate local control; tray/UI "Emergency release" does the same |

## Performance principles

* No polling loops: hook thread blocks in `GetMessageW`; tokio tasks wait on channels/sockets; the
  injector waits in `recv_timeout`.
* No allocation in the hook callback; events are small `Copy` structs.
* Logging is `tracing` with a non-blocking file appender; the hook thread never logs per event.
* Latency measurement uses `Instant` (QPC) stamps captured in the hook and checked at socket write
  (capture→send) and on the client between frame decode and `SendInput` return (receive→inject).
  Network RTT comes from heartbeats. The dashboard shows them separately; the "estimated end-to-end"
  value is `capture→send + RTT/2 + receive→inject` and is labelled as an estimate.

## Extensibility

The networking layer sends frames through `FrameWriter`/`FrameReader` over any byte stream, and the
session code talks to a `Transport` trait. A future UDP path for mouse motion would add a second
transport for `INPUT_MOUSE_MOVE` only, with periodic absolute positions and `INPUT_STATE_SNAPSHOT`
providing loss recovery, while keys/buttons stay on TCP. That is intentionally not implemented until
TCP benchmarks exist.
