<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/flowkvm-horizontal-reversed.svg">
    <img src="assets/brand/flowkvm-horizontal.svg" width="320" alt="FlowKVM">
  </picture>
</p>

<p align="center">
  <strong>One keyboard and mouse for all your PCs and Macs.</strong><br>
  Move the pointer off the edge of the screen and keep working on the next PC, with no noticeable delay.
</p>

<p align="center">
  <a href="https://github.com/fabwaseem/flowkvm/releases/latest"><img src="https://img.shields.io/github/v/release/fabwaseem/flowkvm?label=download&color=cfff1a" alt="Latest release"></a>
  <a href="https://github.com/fabwaseem/flowkvm/actions/workflows/ci.yml"><img src="https://github.com/fabwaseem/flowkvm/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-cfff1a.svg" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4" alt="Windows 10 and 11">
  <img src="https://img.shields.io/badge/macOS-11%2B-555555" alt="macOS 11 or later">
  <img src="https://img.shields.io/badge/Linux-x64-E95420" alt="Linux x64">
</p>

<p align="center">
  <a href="https://fabwaseem.github.io/flowkvm/">Website</a> ·
  <a href="https://github.com/fabwaseem/flowkvm/releases/latest">Download</a> ·
  <a href="#install">Install</a> ·
  <a href="#getting-started">Getting started</a> ·
  <a href="ROADMAP.md">Roadmap</a>
</p>

<p align="center">
  <img src="assets/screenshots/5-clipboard.png" width="820" alt="FlowKVM connected to a laptop and sending a folder through the shared clipboard">
</p>

> **Source repository (private).** Users get FlowKVM from the public
> [fabwaseem/flowkvm](https://github.com/fabwaseem/flowkvm): releases, update manifest, website
> and Scoop bucket. CI runs there too (free for public repositories) and checks out this code;
> see [docs/DISTRIBUTION.md](docs/DISTRIBUTION.md).

FlowKVM is a free, open-source software KVM for Windows, macOS and Linux. It turns the keyboard and mouse of one PC
into the keyboard and mouse for all your PCs: a desktop and a laptop, a work PC and a home PC, or a
whole row of machines on one desk. Only keyboard and mouse events travel over your network, never
video, so it feels like the other PC is plugged in.

## Features

- **Near-zero latency.** The input path adds well under a millisecond. A Rust engine runs the
  keyboard and mouse hooks on their own thread, with no polling and no disk access in the path.
- **Shared clipboard.** Copy text, screenshots, pictures, files or whole folders on one PC and paste
  them on the other. Text syncs instantly; files copy only when you paste them, straight into the
  folder you paste in, with a progress panel on both PCs. The mouse never lags meanwhile.
- **Connects with one click.** PCs on the same network find each other. No IP addresses, no host or
  client to choose, no codes to type: click Connect on one PC and Allow on the other.
- **Switch the way you like.** Move the pointer across a screen edge, or press **Ctrl+Alt+1/2/…**
  to jump straight to a PC. **Stay on this PC** turns edges off for games (automatically in
  full-screen apps if you like), and edge rules (push, rest, or hold a key) stop accidental switches.
- **Knows your PCs.** Battery and Wi-Fi signal of each laptop, the tray icon shows which PC has
  the pointer, locking one PC locks the others, and a sleeping PC wakes with one click.
- **Add a PC in seconds.** FlowKVM serves its own installer over your network, so the next PC
  doesn't even need internet access.
- **Secure by default.** Mutually authenticated TLS 1.3, certificates pinned to each paired PC, a
  security number to compare on both screens, and keys encrypted at rest (DPAPI on Windows). No accounts,
  no cloud, no telemetry.
- **Never a stuck key.** Every key is released when control moves or a connection drops. The
  emergency shortcut **Ctrl+Alt+Shift+F12** brings control back from anywhere.
- **Any monitor setup.** Multiple monitors, mixed resolutions and scaling, negative coordinates, a
  visual layout editor and per-edge switching.
- **Feels like Windows 11.** Mica, light and dark themes, a tray icon, and signed automatic updates
  that install when you choose.

## Screenshots

<table>
  <tr>
    <td width="50%"><img src="assets/screenshots/1-home.png" alt="Home: a laptop found on the network, ready to connect"></td>
    <td width="50%"><img src="assets/screenshots/2-connect.png" alt="Connection request with Allow and Decline and a matching security number"></td>
  </tr>
  <tr>
    <td align="center"><sub>PCs on your network show up by themselves</sub></td>
    <td align="center"><sub>One click to allow, with a security number to compare</sub></td>
  </tr>
  <tr>
    <td><img src="assets/screenshots/4-screen-layout.png" alt="Screen layout editor with two PCs side by side"></td>
    <td><img src="assets/screenshots/6-add-a-pc.png" alt="Add a PC: a link to install FlowKVM on another PC"></td>
  </tr>
  <tr>
    <td align="center"><sub>Arrange your PCs the way they sit on your desk</sub></td>
    <td align="center"><sub>Install on the next PC from a link, no internet needed</sub></td>
  </tr>
</table>

## Install

| Method | Command or link |
|---|---|
| Installer | [Download the latest release](https://github.com/fabwaseem/flowkvm/releases/latest) or visit [the website](https://fabwaseem.github.io/flowkvm/) |
| winget | `winget install AnjumLabs.FlowKVM` |
| Scoop | `scoop bucket add flowkvm https://github.com/fabwaseem/flowkvm` then `scoop install flowkvm` |
| Chocolatey | `choco install flowkvm` |

**Requirements:** Windows 10 version 1809 or later, or Windows 11 (64-bit), with the PCs on the same
local network (wired or Wi-Fi). FlowKVM installs per user, so no administrator rights are needed.

### macOS and Linux (beta)

FlowKVM 0.4 adds macOS and Linux. Any mix works: a Windows PC can control a Mac, a Mac can control
a Linux PC, and so on. Keys are sent by physical position, so each PC types with its own keyboard
layout, and Ctrl/Cmd are swapped automatically between a Mac and a PC.

| System | Be controlled | Control other PCs | Package |
|---|---|---|---|
| Windows 10 / 11 | Yes | Yes | Installer, MSI, winget, Scoop, Chocolatey |
| macOS 11+ (Apple silicon and Intel) | Yes | Yes | `.dmg` |
| Linux, X11 session | Yes | Yes | `.deb`, `.AppImage` |
| Linux, Wayland (GNOME 46+, KDE 6.1+) | Yes (virtual input device) | Yes, beta (InputCapture portal) | `.deb`, `.AppImage` |

What works where (0.7):

| Feature | Windows | macOS | Linux |
|---|---|---|---|
| Shared clipboard: text, pictures, files | Yes | Yes | Yes |
| Files copied only when pasted | Yes | Fetched at once | Fetched at once |
| Formatted text (HTML) | Send and receive | Receive | Receive |
| PC-switch shortcuts, Stay on this PC, edge rules | Yes | Yes | X11 |
| Stay on this PC in full-screen apps | Yes | No | No |
| Battery and Wi-Fi shown on the other PC | Yes | Battery | Yes |
| Lock together, wake the screen on arrival | Yes | Yes | Yes |
| Use whichever keyboard and mouse you touch | Yes | Yes | No |
| Explorer / Finder "Send to" | Yes | Command line | Command line |
| Drag files across the screen edge | Yes | Yes | Yes |
| Both keyboards work both ways (two-way) | Yes | Yes | X11 and Wayland |
| Control other PCs | Yes | Yes | X11; Wayland through the portal (beta) |
| Game controllers follow the pointer | Share and receive (ViGEmBus, set up in one click) | Share | Share and receive |
| Sound follows the pointer | Yes | Plays; sends with a loopback device (BlackHole) | Yes (PulseAudio or PipeWire) |
| Phone remote, local API, event commands | Yes | Yes | Yes |
| PCs on different networks (relay) | Yes | Yes | Yes |

On a Mac, FlowKVM asks for **Accessibility** (to be controlled) and **Input Monitoring** (to control
other PCs) in System Settings → Privacy & Security; Home shows what's missing. On Linux under
Wayland, the `.deb` sets up access to `/dev/uinput`; log out and back in once after installing.

The winget and Chocolatey listings go live once their reviews finish; see
[docs/DISTRIBUTION.md](docs/DISTRIBUTION.md). The installer isn't code-signed yet, so Windows may
show "Windows protected your PC" the first time: click **More info**, then **Run anyway**.

## Getting started

1. **Install FlowKVM on one PC** using any method above.
2. **Install it on the other PC.** On the first PC, go to **Home → Add a PC**. It shows a short
   link such as `192.168.1.20:47802`. Open the link in a browser on the other PC and run the
   download; it comes straight from the first PC. If FlowKVM is already installed there, just
   open it.
3. **Connect.** Each PC lists the other under **Home** within a few seconds. On the PC whose
   keyboard and mouse you want to use, click **Connect**, then click **Allow** on the other PC.
   Check that both PCs show the same security number.
4. **Arrange your screens.** In **Screen layout**, drag the other PC next to the edge where it
   sits on your desk, then click **Apply**.

That's it. Paired PCs reconnect by themselves whenever FlowKVM runs on both, and FlowKVM works out
which PC shares its keyboard from how you connected them.

**Getting control back.** FlowKVM keeps running in the tray when you close the window. To return
control to the main PC at any time, press **Ctrl+Alt+Shift+F12**, click **Release control** in
the sidebar, or choose **Emergency release** from the tray icon.

## Updates

FlowKVM checks for new versions in the background, downloads them, and tells you when one is ready.
You choose when to restart. Every update is signature-checked before it installs, and FlowKVM
releases all keys on the other PCs before the installer restarts it. You can turn automatic checks
off in **Settings**. Installs from Scoop are updated with `scoop update flowkvm`.

## Privacy

FlowKVM has no accounts, ads or telemetry. Keyboard, mouse and clipboard data travel only between
your paired PCs, encrypted. The only internet request is the update check, which you can turn off.

## How it works

The engine is written in Rust and is independent of the UI (Tauri 2 and React). On the sharing PC,
low-level keyboard and mouse hooks decide on a dedicated thread whether each event stays local or
goes to another PC. Events are sent over a TLS 1.3 connection and replayed with `SendInput` on the
receiving PC. Ownership is tracked per key press, state snapshots and a watchdog catch dropped
connections, and every disconnect path releases held keys and buttons. Diagnostics show live
p50/p95/p99 latency for each stage.

Read more in [Architecture](docs/ARCHITECTURE.md), [Protocol](docs/PROTOCOL.md) and
[Security](docs/SECURITY.md).

## Building from source

You need Rust (stable), Node.js 22 and the Tauri 2 prerequisites for Windows. Full details are in
[docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

```powershell
cargo test --workspace
cd apps/desktop
npm install
npx tauri build
```

To run a development build next to an installed FlowKVM without either one interfering with the
other, use `./scripts/dev.ps1`.

## Roadmap

Coming next: code signing for Windows and the Microsoft Store, a hosted relay and the phone app in the
app stores, and more languages. The full list is in [ROADMAP.md](ROADMAP.md).

## Contributing

Bug reports, ideas and pull requests are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md).
Please report security issues privately, as described in [SECURITY.md](SECURITY.md).

## Documentation

- [Architecture](docs/ARCHITECTURE.md): data flow, threads, state machines and recovery
- [Protocol](docs/PROTOCOL.md): the binary wire format
- [Security](docs/SECURITY.md): threat model and controls
- [Development](docs/DEVELOPMENT.md): building, testing, benchmarks and troubleshooting
- [Distribution](docs/DISTRIBUTION.md): where FlowKVM is published and how
- [Brand](docs/BRAND.md): logo files, colours and usage
- [Changelog](CHANGELOG.md)

## License

[MIT](LICENSE). Copyright © 2026 [Anjum Labs](https://fabwaseem.com). Made by
[fabwaseem](https://fabwaseem.com).
