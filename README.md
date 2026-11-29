<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/flowkvm-horizontal-reversed.svg">
    <img src="assets/brand/flowkvm-horizontal.svg" width="320" alt="FlowKVM">
  </picture>
</p>

# FlowKVM

[![CI](https://github.com/fabwaseem/flowkvm/actions/workflows/ci.yml/badge.svg)](https://github.com/fabwaseem/flowkvm/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/fabwaseem/flowkvm)](https://github.com/fabwaseem/flowkvm/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-cfff1a.svg)](LICENSE)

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

1. Download `FlowKVM_x.y.z_x64-setup.exe` from the
   [latest release](https://github.com/fabwaseem/flowkvm/releases/latest) and install it on both PCs.
2. Main PC: Settings → Role **Host**. Laptop: Settings → Role **Client**.
3. Main PC: Devices → **Pair new device**. Laptop: Devices → enter the code.
4. Main PC: Arrangement → place the laptop next to the edge you want → **Save layout**.

The engine keeps running when the window is closed (tray icon). Tray → Emergency release or the
hotkey always returns control to the main PC.

## Updates

Installed copies check GitHub Releases in the background and show a banner (and a tray item)
when a new version is available. Updates are signature-verified before installing; FlowKVM
releases every remote key before the installer restarts it. Toggle in Settings → Updates.

## Building from source

See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md). Quick version:

```powershell
cargo test --workspace
cd apps/desktop; npm install; npx tauri build
```

## Status

MVP (milestones 1–5 implemented, milestone 6 benchmarks and installer in place). See
[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) for what has been tested and measured — including what
has **not** yet been verified on two physical machines.

## Documentation

* [Architecture](docs/ARCHITECTURE.md) — data flow, threads, state machines, recovery
* [Protocol](docs/PROTOCOL.md) — binary wire format v1
* [Security](docs/SECURITY.md) — threat model and controls
* [Development](docs/DEVELOPMENT.md) — building, testing, benchmarks, troubleshooting
* [Brand](docs/BRAND.md) — logo files, colours, usage rules
* [Contributing](CONTRIBUTING.md) · [Security policy](SECURITY.md) · [Changelog](CHANGELOG.md)

## License

[MIT](LICENSE)
