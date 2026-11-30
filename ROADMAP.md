# FlowKVM roadmap

What FlowKVM does today, what comes next, and ideas for later. Order within a section is rough
priority. Effort: **S** = days, **M** = a week or two, **L** = several weeks.

Have an idea or need one of these sooner? Open an issue or a discussion on GitHub.

## Shipped

| Version | Highlights |
|---|---|
| 0.1 | Rust engine: low-level hooks, `SendInput`, multi-monitor edge switching, ownership-at-press routing, never-stuck-keys guarantees (snapshots, watchdog, release-all, emergency hotkey); TLS 1.3 with certificate pinning and SPAKE2 pairing; diagnostics with p50/p95/p99; Wi-Fi low-latency mode; tray app; automatic signed updates; CI and open-source setup |
| 0.2 | Windows 11 style UI (Mica, settings cards); PCs find each other automatically; no host/client roles to choose; one-click connect with Accept / Decline and a matching security number; forgetting a PC removes it on both sides; background updates with one-click restart and "What's new"; every push to `main` releases automatically |
| 0.2.3 | **Add a PC**: install FlowKVM on another PC from a link served by this one, no internet needed |
| 0.3 | **Shared clipboard for pictures and files** (second encrypted connection; progress, size limit, safe receive folder) |
| 0.3.x | Website, Scoop, winget and Chocolatey publishing from CI |
| 0.4 | **macOS and Linux** (beta); protocol 2 with keys by physical position, lock-key sync, Ctrl/Cmd swap |
| 0.5 | Arrange each screen of another PC on its own; screens compared in real pixels (Mac Retina included); optional crossing to screens across a gap; pointer highlight on arrival; one-click **Swap** of who controls whom; Wi-Fi latency work (priority marking, radio keep-awake, stale-move collapsing) |
| 0.6 | Files copy when pasted (Windows virtual files), transfer progress outside the app, faster text sync |
| 0.7 | **Hotkeys to switch PCs** and a PC switcher (tray, Devices); **Stay on this PC** (hotkey, tray, sidebar, automatic in full-screen apps); edge rules (push, rest, hold a key; per PC); per-PC pointer and scroll speed; tray shows which PC has the pointer; battery, Wi-Fi and latency of each PC; **lock together**, wake the screen on arrival, **Wake-on-LAN**; use whichever keyboard and mouse you touch (automatic swap); Explorer **Send to** and a choosable folder for received files; formatted (HTML) clipboard text; one-click diagnostics zip; command line actions (`--switch`, `--stay`, `--wake`, `--send`); keyboard navigation and high-contrast pass |

## Next

| Feature | What it does | Effort |
|---|---|---|
| **Code signing** | Removes "Windows protected your PC" and unlocks an EXE listing in the Microsoft Store; needs a paid certificate in Anjum Labs' name (SignPath's free programme was ruled out because it would show SignPath Foundation as the publisher); signing step in the release workflow | S (+ certificate cost) |
| **Microsoft Store** | EXE listing after code signing; Store updates from CI via the submission API | S |
| **Drag files across the screen edge** | Drag a file on one PC and drop it on the other (copy, Send to and paste already work) | M |
| **True peer-to-peer input** | Both PCs capture at once and either can drive the other without a swap (0.7 swaps roles automatically when you touch the other PC's keyboard or mouse) | L |
| **Formatted text from Mac and Linux** | They receive formatted text since 0.7; sending it needs HTML reading on those systems | S |
| **Full-screen detection on Mac and Linux** | "Stay on this PC while a full-screen app is in front" is Windows only | S |

## Cross-platform (macOS and Linux)

Research is done: see [docs/CROSS_PLATFORM.md](docs/CROSS_PLATFORM.md) for the feasibility verdict,
per-OS designs, risks and costs.

| Phase | Scope | Effort |
|---|---|---|
| 0. Protocol 2 ✅ (done) | Keys by physical position (USB HID codes), lock-key state sync, logical coordinates with scale, scroll normalisation, per-PC Ctrl↔Cmd mapping, capability exchange; built and tested on Windows first | M |
| 1. macOS receives input ✅ (0.4.0, beta) | Event injection, displays, clipboard, sleep/lock, permission onboarding, Local Network handling, signed + notarized builds (needs the $99/yr Apple Developer Program) | L |
| 2. macOS shares input ✅ (0.4.0, beta) | Event tap with watchdog, cursor freeze, Secure Input detection | L |
| 3. Linux receives input ✅ (0.4.0: X11 + uinput; libei later) | Backend probing; libei via the RemoteDesktop portal (GNOME, KDE), XTest (X11), uinput fallback; AppImage + .deb | L |
| 4. Linux shares input ◐ (0.4.0: X11; Wayland portal next) | InputCapture portal + libei (GNOME 46+, KDE 6.1+), X11 grabs, layer-shell (Sway/Hyprland, experimental) | L |
| 5. Cross-OS polish ✅ (0.7) | "Add a PC" points each visitor to the right download for its OS, per-backend diagnostics, support matrix in the README | M |

## Later / ideas

- **Mobile companion**: use a phone as a touchpad and keyboard for any PC; see which PC has control.
- **Internet / remote mode**: connect PCs on different networks through a relay or a WireGuard-style
  tunnel (pairing stays end-to-end).
- **Multiple profiles**: "Home desk" vs "Office" layouts that switch automatically by network.
- **Game controller sharing**: forward an Xbox/HID gamepad to the active PC.
- **Audio follows the pointer**: optional low-latency audio routing to the PC in control.
- **Shared screensaver and power policy**: idle and sleep timers that consider activity on all PCs.
- **Automation**: a local API on top of the 0.7 command line actions (`--switch`, `--stay`,
  `--wake`, `--send`), for Stream Deck plugins and scripts that need answers back.
- **Localisation**: translated UI and installer.
- **Enterprise options**: policy-managed settings, MSI installer, pre-paired fleets.
- **Plugins**: hooks for custom actions when control moves between PCs.

## Principles

Every feature has to keep what FlowKVM is for: sub-millisecond input path, no stuck keys, encrypted
and paired-only connections, and no setup beyond clicking Connect. Features that would add latency
to the input path run on separate connections or threads, like file transfers do.
