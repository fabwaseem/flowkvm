# FlowKVM

Ultra-low-latency software KVM for Windows. One physical mouse and keyboard on your main PC
seamlessly control a Windows laptop over the LAN: push the pointer off a screen edge and it appears
on the laptop. Only input events travel over the network — no video.

* **Rust engine** independent of the UI: low-level hooks on a dedicated thread, `SendInput`
  injection, bounded queues, no polling, no disk I/O in the input path.
* **Secure by default**: mutually authenticated TLS 1.3, SPAKE2 device pairing with one-time codes,
  DPAPI-protected keys, no inbound injection endpoint on the laptop.
* **Never a stuck key**: ownership-at-press routing, state snapshots, watchdog, release-all on
  every disconnect path, emergency hotkey (Ctrl+Alt+Shift+F12).
* **Multi-monitor aware**: any arrangement, negative coordinates, mixed resolutions and DPI,
  visual arrangement editor with per-edge enable/disable.
* **Measured**: live p50/p95/p99 for every pipeline stage; benchmark tool for 125–8000 Hz.

## Quick start

1. Install FlowKVM on both PCs (`apps/desktop` → `npx tauri build`, then run the NSIS installer).
2. Main PC: Settings → Role **Host**. Laptop: Settings → Role **Client**.
3. Main PC: Devices → **Pair new device**. Laptop: Devices → enter the code.
4. Main PC: Arrangement → place the laptop next to the edge you want → **Save layout**.

The engine keeps running when the window is closed (tray icon). Tray → Emergency release or the
hotkey always returns control to the main PC.

## Status

MVP (milestones 1–5 implemented, milestone 6 benchmarks and installer in place). See
[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) for what has been tested and measured — including what
has **not** yet been verified on two physical machines.

## Documentation

* [Architecture](docs/ARCHITECTURE.md) — data flow, threads, state machines, recovery
* [Protocol](docs/PROTOCOL.md) — binary wire format v1
* [Security](docs/SECURITY.md) — threat model and controls
* [Development](docs/DEVELOPMENT.md) — building, testing, benchmarks, troubleshooting
