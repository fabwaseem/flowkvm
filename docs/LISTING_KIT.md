# Listing kit

Copy-paste material for software directories and download sites (SourceForge, AlternativeTo,
Softpedia, Uptodown, MajorGeeks, FileHorse, Product Hunt, SaaSHub, OpenAlternative…). Where to
submit and in what order: [DISTRIBUTION.md](DISTRIBUTION.md#download-sites-and-directories).

Keep every listing identical to this page. When something here changes (a new headline feature,
a new install command), update this file first, then the listings that show it.

## Basics

| Field | Value |
|---|---|
| Name | FlowKVM |
| Publisher / company | Anjum Labs |
| Developer / author | fabwaseem |
| Publisher website | https://fabwaseem.com |
| Product website | https://fabwaseem.github.io/flowkvm/ |
| Source code | https://github.com/fabwaseem/flowkvm |
| Download (always the newest) | https://github.com/fabwaseem/flowkvm/releases/latest |
| Direct installer (current version) | https://github.com/fabwaseem/flowkvm/releases/download/v0.3.0/FlowKVM_0.3.0_x64-setup.exe |
| Release notes | https://github.com/fabwaseem/flowkvm/releases |
| Support / bug reports | https://github.com/fabwaseem/flowkvm/issues |
| Licence | MIT (free and open source) |
| Price | Free. No ads, no account, no tracking, no in-app purchases |
| Current version | 0.3.0 |
| Installer size | 4.4 MB |
| Operating system | Windows 10 (version 1809) or later, Windows 11; 64-bit (x64) |
| Install type | Per-user installer (no administrator rights needed); updates itself |
| Language | English |
| Category | Utilities → Network tools (alternatives: Desktop enhancements, Productivity, Remote control) |
| Tags | kvm, software kvm, mouse sharing, keyboard sharing, multi-pc, clipboard sharing, multi-monitor, productivity, open source |
| Alternative to | Synergy, Mouse Without Borders, ShareMouse, Barrier, Input Leap, Logitech Flow, Microsoft Garage Mouse Without Borders |
| Install with a package manager | `winget install AnjumLabs.FlowKVM`, `choco install flowkvm`, Scoop: `scoop bucket add flowkvm https://github.com/fabwaseem/flowkvm` then `scoop install flowkvm` |

## Names and one-liners

- **Tagline (≤ 60 characters):** One keyboard and mouse for all your Windows PCs
- **Short description (≤ 140 characters):** Free, open-source software KVM for Windows. Move the
  pointer off the screen edge and keep working on the next PC.
- **Summary (≤ 250 characters):** Free, open-source software KVM for Windows: share one keyboard
  and mouse between PCs on your network with near-zero latency, plus a shared clipboard for
  text, pictures and files.

## Medium description (about 80 words)

FlowKVM lets you use one keyboard and mouse across all the Windows PCs on your desk. Move the
pointer off the edge of the screen and it continues on the next PC, with no noticeable delay.
Copy text, screenshots, pictures or whole folders on one PC and paste them on the other. PCs on
the same network find each other automatically and connect with one click; every connection is
encrypted. FlowKVM is free, open source, needs no account and updates itself.

## Long description

FlowKVM is a free, open-source software KVM for Windows. It turns the keyboard and mouse of one PC
into the keyboard and mouse for all your PCs: a desktop and a laptop, a work PC and a home PC, or
a whole row of machines on one desk.

**How it works.** Install FlowKVM on each PC. PCs on the same network find each other by
themselves. Click Connect on one, Accept on the other, and drag the screens into place. From then
on, push the pointer off the edge of a screen and it appears on the next PC, together with the
keyboard. Paired PCs reconnect automatically whenever both are on.

**Features**

- Near-zero latency: the input path adds well under a millisecond, so typing, gaming and drawing
  feel local. Only keyboard and mouse events travel over the network, never video.
- Shared clipboard: copy and paste text, screenshots, pictures, files and whole folders between
  PCs. Files travel on a separate connection, so the mouse never lags during a transfer.
- One-click setup: no IP addresses, no host or client to choose, no codes to type. Both PCs show
  the same security number so you know you are connecting to the right one.
- Add a PC in seconds: FlowKVM shares its own installer over your network, so the second PC
  doesn't even need internet access.
- Secure: TLS 1.3 encryption with certificates pinned to each paired PC; keys are protected by
  Windows. Nothing goes to the internet, and there are no accounts.
- Never a stuck key: keys are always released when control moves or a connection drops, and an
  emergency hotkey (Ctrl+Alt+Shift+F12) brings control back instantly.
- Any monitor setup: multiple monitors, mixed resolutions and scaling, any arrangement, with a
  visual layout editor and per-edge switching.
- Modern Windows 11 design with light and dark themes; runs quietly in the system tray.
- Automatic, signed updates in the background, with a one-click restart.
- Free and open source under the MIT licence, made by Anjum Labs.

**Requirements:** Windows 10 version 1809 or later (Windows 11 supported), 64-bit, and both PCs on
the same local network (wired or Wi-Fi).

## What's new in 0.3

- Copy and paste pictures and files between PCs, with progress, a size limit and a safe receive
  folder.
- "Add a PC": install FlowKVM on another PC from a link served by the first one.
- One-click Accept / Decline instead of pairing codes.
- Available from winget, Scoop and Chocolatey.

## Product Hunt / launch post

- **Name:** FlowKVM
- **Tagline:** One keyboard and mouse for all your Windows PCs
- **Topics:** Productivity, Open Source, Windows, Developer Tools
- **First comment (maker):**

  > Hi everyone, I'm fabwaseem from Anjum Labs. I work on a desktop and a laptop side by side
  > and got tired of reaching for two keyboards. The existing tools either felt laggy, needed
  > fiddly setup or cost money, so I built FlowKVM: move the pointer off the screen edge and keep
  > working on the next PC. It's written in Rust, adds well under a millisecond of latency,
  > connects with one click and also shares the clipboard, including pictures and files. It's
  > free and open source (MIT). I'd love your feedback, especially on multi-monitor setups.

## Images

Most sites want a logo and two to five screenshots. Logos are in [`assets/brand/`](../assets/brand)
(SVG); export PNGs at the sizes each site asks for.

| Use | File |
|---|---|
| Square icon / logo | `assets/brand/flowkvm-app-icon.svg` (PNG: `site/icon-128.png`, `apps/desktop/src-tauri/icons/`) |
| Horizontal logo on light | `assets/brand/flowkvm-horizontal.svg` |
| Horizontal logo on dark | `assets/brand/flowkvm-horizontal-on-dark.svg` |

**Screenshots** are in [`assets/screenshots/`](../assets/screenshots): real captures of the app
window (dark theme, 1702×1196 PNG), with neutral PC names "Desktop" and "Laptop". Upload them in
this order; the captions fit most sites' caption fields.

| File | Caption |
|---|---|
| `1-home.png` | PCs on your network show up by themselves: click Connect |
| `2-connect.png` | One click to accept, with a security number to compare on both PCs |
| `3-connected.png` | Connected: move the pointer off the screen edge to cross over |
| `4-screen-layout.png` | Drag your PCs to match your desk, across any number of monitors |
| `5-clipboard.png` | Copy files and folders on one PC and paste them on the other |
| `6-add-a-pc.png` | Install FlowKVM on another PC from a link, no internet needed |

Sites that allow one screenshot only: use `5-clipboard.png` (it shows a connected PC and the
shared clipboard at once). To retake them, run the app under a separate `FLOWKVM_HOME` named
"Desktop" with a headless peer named "Laptop" (`FLOWKVM_DEVICE=laptop`); see
[DEVELOPMENT.md](DEVELOPMENT.md).

## Answers to common form questions

- **Does it contain ads, bundled software or tracking?** No.
- **Does it need an internet connection?** No. Only for checking updates, which can be turned off.
- **Is it portable?** The Scoop package runs as a portable app; the regular installer installs
  per user.
- **Silent install switch:** `/S`
- **Uninstall:** Settings → Apps, or `winget uninstall AnjumLabs.FlowKVM`.
- **Is the download signed?** Updates are signed and verified by the app. The installer is not
  Authenticode-signed yet, so Windows SmartScreen may show a warning on first run (code signing
  is on the roadmap).
- **Contact:** through https://fabwaseem.com or GitHub issues.
