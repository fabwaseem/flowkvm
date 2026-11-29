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
* **Secure by default**: mutually authenticated TLS 1.3, one-click pairing bound to each PC's certificate,
  DPAPI-protected keys, no inbound injection endpoint on the laptop.
* **Never a stuck key**: ownership-at-press routing, state snapshots, watchdog, release-all on
  every disconnect path, emergency hotkey (Ctrl+Alt+Shift+F12).
* **Shared clipboard**: copy text, screenshots, pictures and whole files or folders on one PC and
  paste them on the other. Files travel on their own encrypted connection, so typing never lags.
* **Multi-monitor aware**: any arrangement, negative coordinates, mixed resolutions and DPI,
  visual arrangement editor with per-edge enable/disable.
* **Measured**: live p50/p95/p99 for every pipeline stage; benchmark tool for 125–8000 Hz.

## Quick start

1. Download `FlowKVM_x.y.z_x64-setup.exe` from the
   [latest release](https://github.com/fabwaseem/flowkvm/releases/latest) and install it on one PC.
2. Install it on the other PC from the first one: **Home → Add a PC** shows a short link such as
   `192.168.1.20:47802`. Open it in a browser on the other PC and run the download (it comes
   straight from the first PC; no internet needed). Already installed there? Just open FlowKVM:
   each PC lists the other under **Home → Connect a PC** within a few seconds.
3. On the PC whose keyboard and mouse you want to use, click **Connect** next to the other PC and
   choose **This PC's keyboard and mouse**. The other PC asks to connect: click **Accept**.
   (You can also start from the other PC and pick its keyboard and mouse instead.)
4. **Screen layout** → drag the other PC next to the edge you want → **Apply**.

Paired PCs reconnect by themselves whenever FlowKVM runs on both. Which PC shares and which is
controlled is decided by how you connect them; FlowKVM switches roles automatically.

The engine keeps running when the window is closed (tray icon). Tray → Emergency release, **Release control** in
the sidebar or the hotkey (Ctrl+Alt+Shift+F12) always returns control to the main PC.

## Roadmap

What's next (switch hotkeys, code signing, macOS and Linux, and more): see [ROADMAP.md](ROADMAP.md).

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
