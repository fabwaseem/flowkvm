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
| 0.8 | Settings search and regrouping; options that work across PCs set once on the PC that shares; **sound** on Mac and Linux; **controllers** from Mac and Linux, one-click driver setup; phone remote QR code and the **FlowKVM Remote** phone app (source); command tests; fixes for two-way control, keep awake, large files, the drop zone |
| 0.7 (also) | **Two-way control** (both PCs' keyboards and mice drive both, no swap); **drag files across the screen edge** (drop zone); **Linux Wayland** can control other PCs (InputCapture portal + libei); **phone remote** (touchpad and keyboard in a phone's browser); connect across networks by name (Tailscale, WireGuard, port forwarding); **game controllers** and **sound** follow the pointer; arrangements per network; keep awake together; commands on events (plugins) and a **local API**; managed settings (`policy.toml`) and an **MSI** installer; German and Spanish; formatted text from Mac and Linux; full-screen detection on Linux X11 |
| 0.9 | **One phone remote** for the browser and the app (every touchpad gesture, keys, media, layouts, themes), the phone's pointer crosses PCs at the edge; **dim the other screens**, **find my pointer** (Ctrl or shake), **stay on a PC for chosen apps**, **hot corners**, **sleep / restart / shut down all PCs**, a label showing **where the pointer will go**; live phone typing |
| 0.9.2 | Phone remote: **presentation mode** and laser pointer, **air mouse**, **number pad** and your own buttons, **clipboard both ways**, **photos and files** to the PC, **wake a PC** from the app; **UAC prompts and the sign-in screen** on Windows (optional SYSTEM helper); **clipboard history across PCs**; **type on all PCs at once**; **key mappings per PC**; full-screen detection on **macOS**; **pre-paired fleets** (`fleet_code`); **French and Portuguese** |

## Next

| Feature | What it does | Effort |
|---|---|---|
| **Code signing** | Removes "Windows protected your PC" and unlocks an EXE listing in the Microsoft Store; needs a paid certificate in Anjum Labs' name (SignPath's free programme was ruled out because it would show SignPath Foundation as the publisher); signing step in the release workflow | S (+ certificate cost) |
| **Microsoft Store** | EXE listing after code signing; Store updates from CI via the submission API | S |
| **Phone apps in the stores** | The app's source is in `apps/mobile` since 0.8; store listings need developer accounts, signing and store review | M (+ accounts) |
| **More languages** | German, Spanish, French and Portuguese since 0.9.2; more languages, the installer, and longer help texts | S per language |
| **Full-screen detection on Wayland** | Windows, macOS and Linux X11 have it; Wayland has no way for an app to see other apps' windows (would need one per desktop: GNOME extension, KDE script) | M |
| **Mac sound without a loopback device** | Capture what a Mac plays with Core Audio taps (macOS 14.2+) instead of BlackHole | M |

## Bigger features

| Feature | What it does | What it needs | Effort |
|---|---|---|---|
| **Notifications from other PCs** | A notification on the laptop shows on the screen you are using | Windows only lets packaged (Store/MSIX) apps read notifications; macOS has no API for other apps' notifications | M (+ MSIX packaging) |
| **A phone or tablet as a screen** | Use a phone or tablet as a small extra screen for a PC | A virtual display driver on Windows (signed by Microsoft) and screen capture + video streaming | L |
| **Share a USB device** | Use a webcam, printer or other USB device of one PC from another | A USB-over-network driver (like usbip-win), kernel-signed | L |

## Cross-platform (macOS and Linux)

Research is done: see [docs/CROSS_PLATFORM.md](docs/CROSS_PLATFORM.md) for the feasibility verdict,
per-OS designs, risks and costs.

| Phase | Scope | Effort |
|---|---|---|
| 0. Protocol 2 ✅ (done) | Keys by physical position (USB HID codes), lock-key state sync, logical coordinates with scale, scroll normalisation, per-PC Ctrl↔Cmd mapping, capability exchange; built and tested on Windows first | M |
| 1. macOS receives input ✅ (0.4.0, beta) | Event injection, displays, clipboard, sleep/lock, permission onboarding, Local Network handling, signed + notarized builds (needs the $99/yr Apple Developer Program) | L |
| 2. macOS shares input ✅ (0.4.0, beta) | Event tap with watchdog, cursor freeze, Secure Input detection | L |
| 3. Linux receives input ✅ (0.4.0: X11 + uinput; libei later) | Backend probing; libei via the RemoteDesktop portal (GNOME, KDE), XTest (X11), uinput fallback; AppImage + .deb | L |
| 4. Linux shares input ✅ (0.4.0: X11; 0.7: Wayland portal, beta) | InputCapture portal + libei (GNOME 46+, KDE 6.1+), X11 grabs, layer-shell (Sway/Hyprland, experimental) | L |
| 5. Cross-OS polish ✅ (0.7) | "Add a PC" points each visitor to the right download for its OS, per-backend diagnostics, support matrix in the README | M |

## Later / ideas

- **Shared screensaver**: one screensaver timer across all PCs (0.7 keeps connected PCs awake
  while one is in use).

## Principles

Every feature has to keep what FlowKVM is for: sub-millisecond input path, no stuck keys, encrypted
and paired-only connections, and no setup beyond clicking Connect. Features that would add latency
to the input path run on separate connections or threads, like file transfers do.
