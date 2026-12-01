# FlowKVM Development

## Prerequisites (Windows 11)

* Rust stable (MSVC toolchain) with `clippy` and `rustfmt`: `winget install Rustlang.Rustup`
* Visual Studio Build Tools (C++ workload) — required by the MSVC linker
* Node.js 20+ (for the Tauri/React UI)
* WebView2 runtime (preinstalled on Windows 11)

## Layout

```
crates/protocol        wire format, no I/O                       (portable)
crates/state           pressed-state tracking, sequencing         (portable)
crates/screen-layout   topology + edge transitions                (portable)
crates/diagnostics     lock-free latency windows                  (portable)
crates/security        identity, SPAKE2 pairing, auth, TLS        (portable; DPAPI on Windows)
crates/networking      framing, TCP+TLS transport, discovery      (portable)
crates/input-windows   hooks, SendInput, monitors, clipboard      (Windows only)
crates/core            engine, router, host/client, harness       (portable logic + Windows glue)
apps/desktop           Tauri 2 + React UI (src/, src-tauri/)
apps/headless          flowkvmd: engine without UI
tools/benchmark        flowkvm-bench: latency + stress
tools/protocol-test    flowkvm-protocol-test: round trip, fuzz, throughput
```

## Everyday commands

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets      # must be warning-free
cargo test --workspace                       # incl. TLS loopback end-to-end
```

UI:

```powershell
cd apps/desktop
npm install
npx tauri dev          # hot-reloading app (engine runs for real: hooks are installed!)
npx tauri build        # release exe + NSIS installer in target/release/bundle/nsis
```

The easy way, safe next to an installed FlowKVM (own app id, data folder `%APPDATA%\FlowKVM-dev`
and ports 47810/47811):

```powershell
./scripts/dev.ps1
```

To try the connect flow on one PC, run a headless second instance in another terminal. It shows
up in the dev app as `TEST-PEER` and takes commands (`nearby`, `connect YOUR-PC share|receive`,
`accept NAME`, `decline NAME`, `quit`); its own sharing is off so it never takes your input:

```powershell
./scripts/peer.ps1
```

Both set `FLOWKVM_SHARED_DISCOVERY=1`, a development-only switch that lets two instances on one
PC share the discovery port. `FLOWKVM_HOME` selects any other data folder, and
`FLOWKVM_DEVICE=laptop` (or `desktop`) overrides how the PC presents itself, for example to make a
test peer show up as a laptop.

`FLOWKVM_LOG_STDERR=1` mirrors logs to the console. Logs live in `%APPDATA%\FlowKVM\logs`.

## What the tests cover

| area | where |
|---|---|
| Golden byte vectors, every message round trip, header/length/enum/UTF-8 rejection, streaming decode | `crates/protocol/tests/compat.rs` |
| Key/button tracking, extended keys, release-all, snapshots, sequencing, stale sessions, duplicates, ownership routing, watchdog, 20 k randomized session ops | `crates/state` |
| Multi-monitor, negative coordinates, above/below/left/right, mixed DPI, gaps, dead zones, disabled edges, tolerance, overflow | `crates/screen-layout` |
| SPAKE2 pairing incl. wrong code and MITM fingerprints, MAC binding, TLS config, DPAPI | `crates/security` |
| Framed I/O batching, oversized headers, real mutual TLS 1.3 handshake, discovery beacons, backoff | `crates/networking` |
| Router: edge switching, park deltas, ownership-at-press, button lock, cooldown, emergency hotkey, queue overflow abort, dead-target self-heal, relative mode | `crates/core/src/router/tests.rs` |
| Handshake: pair → auth → reconnect without code, wrong code, unpaired, inactive pairing, unpaired-after-the-fact | `crates/core/src/session.rs` |
| **End-to-end over TLS loopback**: pair, route, inject, abrupt connection kill with keys + button held → client releases, host regains input, automatic reconnect with new session; emergency hotkey; clipboard both ways without echo | `crates/core/src/loopback_tests.rs` |

## Benchmarks

```powershell
cargo build --release -p flowkvm-bench -p flowkvm-protocol-test
target\release\flowkvm-bench.exe pipeline --rates 125,500,1000,2000,4000,8000 --seconds 3
target\release\flowkvm-bench.exe pipeline --rates 1000,4000 --load
target\release\flowkvm-bench.exe disconnect --iterations 25
target\release\flowkvm-bench.exe native --samples 2000      # nudges the cursor ±1 px
target\release\flowkvm-protocol-test.exe all 300000
```

### Results on the development machine (Windows 11 Pro build 26300, release build, 2026-11-29)

**Pipeline** = router decision → bounded queue → frame encode → TLS 1.3 → TCP loopback → TLS →
frame decode → injector thread (recording sink instead of `SendInput`). This is FlowKVM's own
software overhead on one machine. It excludes the physical LAN and `SendInput` itself.

| rate | sent | injected | lost | dup | p50 | p95 | p99 | max |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 125 Hz | 375 | 375 | 0 | 0 | 63 µs | 93 µs | 113 µs | 317 µs |
| 500 Hz | 1 500 | 1 500 | 0 | 0 | 34 µs | 65 µs | 79 µs | 150 µs |
| 1 000 Hz | 3 000 | 3 000 | 0 | 0 | 23 µs | 55 µs | 77 µs | 181 µs |
| 2 000 Hz | 6 000 | 6 000 | 0 | 0 | 30 µs | 66 µs | 91 µs | 513 µs |
| 4 000 Hz | 12 000 | 12 000 | 0 | 0 | 26 µs | 57 µs | 79 µs | 642 µs |
| 8 000 Hz | 24 000 | 24 000 | 0 | 0 | 25 µs | 36 µs | 68 µs | 698 µs |

Under load (a 256 KiB clipboard update every 20 ms on the same connection): 1 kHz p50 27 µs /
p99 79 µs; 4 kHz p50 22 µs / p99 164 µs. Large clipboard writes cause head-of-line blocking on
the shared TLS stream: that is visible in p99 and is the main argument for a future separate
channel for bulk data.

Low rates show higher p50 because the receiving threads go idle between events and pay wake-up
latency. The benchmark's CPU column is dominated by its own spin-wait pacing thread and is not
FlowKVM's CPU cost; see the statistics in the diagnostics zip (Settings → Save diagnostics) for that.

**Disconnect stress** (25 iterations, 4 keys + 1 button held, connection killed abruptly):
0 stuck keys/buttons; release completed p50 157 µs / max 248 µs after the client observed the
loss; reconnect to a new authenticated session p50 0.77 ms / p95 1.19 ms on loopback.
On a real LAN a pulled cable produces no EOF: the client watchdog (1.5 s) releases input and the
2 s session timeout triggers reconnect, so expect ~1.5–2 s detection there.

**Native Windows baseline** (same machine): `SendInput` → `WH_MOUSE_LL` delivery p50 18 µs,
p95 87 µs, p99 172 µs. The `SendInput` call itself returns after p50 133 µs / p99 401 µs because
it waits for every low-level hook in the system. That call cost is paid once per injected batch on
the client and is larger than FlowKVM's own pipeline overhead.

**Codec**: a mouse-move frame is 33 bytes; encode 18 ns, decode 25 ns.

### What these numbers do not show

* Real LAN latency: see *Network RTT* in the diagnostics zip (Settings → Save diagnostics; heartbeat RTT over TLS).
* Hardware path (USB polling, driver) on the host: identical with or without FlowKVM.
* End-to-end on two machines is shown on the dashboard as an **estimate**
  (capture→send + RTT/2 + receive→inject). Clocks are not synchronised, so it is not a direct
  measurement.

## Testing on two machines

1. Build the installer (`npx tauri build`) and install it on both PCs (or copy
   `target\release\flowkvm-desktop.exe`).
2. Main PC: Home → **Connect** next to the laptop → *This PC's keyboard and mouse*.
3. Laptop: click **Accept** in the prompt that appears (both show the same security number).
4. Main PC: Screen layout → drag the laptop next to the monitor edge you want → Apply.
5. Move the pointer across that edge.

Failure drills worth doing on real hardware: pull the laptop's cable while holding Shift; kill
FlowKVM on the host with Task Manager mid-drag; sleep/resume the laptop; change the main PC's
display arrangement in Windows settings while connected.

## Wi-Fi

FlowKVM works over Wi-Fi as long as both PCs are on the same LAN (not a guest network, no AP/client
isolation). Two things make Wi-Fi feel laggy, and FlowKVM addresses both while a session is up:

* **Radio power saving and background scans.** The adapter sleeps between beacons (~100 ms) and
  periodically scans other channels, producing RTT spikes of 100–600 ms. FlowKVM enables WLAN
  *media streaming mode* (`WlanSetInterface`, the switch game-streaming apps use) and disables
  background scans on connected adapters, re-applying every 3 s, and turns it off when no session
  is connected. Windows reverts it automatically if FlowKVM exits or crashes (verified). Toggle:
  Settings → Network → Wi-Fi low-latency mode.
* **Process power throttling.** Windows 11 throttles background processes (EcoQoS), which slows
  the injector waking up. FlowKVM opts out at startup and runs the injector and network threads
  at high priority.

Measured on the development PC (desktop on mains power, 2.4 GHz 802.11n, 100 pings at 250 ms
to the router): mode off p50 2 / p99 11 ms, mode on p50 2 / p99 18 ms, so no difference there,
because a mains-powered desktop doesn't power-save its radio. The benefit is expected on laptops
on battery. Measure your own with:

```powershell
./scripts/wifi-latency.ps1 -Count 100          # with FlowKVM disconnected (mode off)
./scripts/wifi-latency.ps1 -Count 100          # again while connected (mode on)
```

Beyond software: use **5 GHz or 6 GHz** rather than 2.4 GHz, keep the laptop plugged in or on the
*Best performance* power mode, and set the adapter's *MIMO power save* / *roaming aggressiveness*
options (Device Manager → adapter → Advanced) to the lowest-latency values.

## Troubleshooting

| symptom | cause / fix |
|---|---|
| Client says "Timed out" | Wrong IP, host asleep, or the host firewall drops TCP 47800. The installer adds rules for private networks; on a *Public* network profile they don't apply. |
| Client says "Connection refused" | FlowKVM not running on the host, host is in Client role, or a different port. |
| Laptop never discovers the host | UDP 47801 blocked on the laptop, or the networks differ (guest Wi-Fi isolation). Enter the host IP manually. |
| Pointer stops at the edge | No lime transition on that edge in Arrangement, the client is offline, sharing is off, or a mouse button is held (switching is blocked while dragging). |
| Typing doesn't reach an admin window on the laptop | Windows UIPI. Run FlowKVM on the laptop as administrator. |
| Nothing works on the lock screen / UAC prompt | Secure desktop. By design, FlowKVM does not bypass it. |
| Stuck in remote control | Press the emergency hotkey (default Ctrl+Alt+Shift+F12) or use tray → Emergency release. |
