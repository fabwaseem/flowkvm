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
| 0.9.3 | **Synced settings** (changed on one PC, changed on all); **another PC's microphone and camera**; the **phone as a connected device**; **Mac sound without a loopback device** (Core Audio taps, macOS 14.2+); find my pointer as a spotlight |
| Next release | **Screens off together** (one screen timer for all PCs); **full-screen detection on Linux Wayland** (GNOME extension, KDE script, set up from Settings); **notifications from other PCs and the phone**; **a phone or tablet as a screen**; Italian, Dutch, Polish, Japanese and Simplified Chinese |

## Next

These need something only the maintainer can get: a paid certificate, store accounts or a
kernel-signed driver. The code side is ready or small.

| Feature | What it does | What it needs | Effort |
|---|---|---|---|
| **Code signing** | Removes "Windows protected your PC" and unlocks an EXE listing in the Microsoft Store | A paid certificate in Anjum Labs' name (SignPath's free programme was ruled out because it would show SignPath Foundation as the publisher); then a signing step in the release workflow | S (+ certificate cost) |
| **Microsoft Store** | EXE listing; Store updates from CI via the submission API | Code signing and a Partner Center account | S |
| **Notifications sent from Windows** | Windows PCs send their notifications too (they already show other PCs' and the phone's) | Windows only lets packaged (MSIX) apps read notifications: an MSIX build, which needs code signing. macOS has no API for other apps' notifications | M |
| **Phone apps in the stores** | FlowKVM Remote on Google Play and the App Store (source in `apps/mobile` since 0.8) | Developer accounts, signing keys and store review | M (+ accounts) |
| **Phone as a screen on a Mac** | The Screen view on the phone page for Mac PCs (Windows and Linux X11 have it) | Screen capture through ScreenCaptureKit and the Screen Recording permission | S |
| **A phone or tablet as an extra screen** | A real extra screen rather than a copy of one | A virtual display driver signed by Microsoft; works today with a third-party driver (pick its screen in the Screen view) | L |
| **Share a USB device** | Use a webcam, printer or other USB device of one PC from another | A USB-over-network driver (like usbip-win), kernel-signed | L |
| **More languages** | Nine besides English now; more on request, the installer, and longer help texts | Translators to check the wording | S per language |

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

- **Phone screen view in video**: H.264 instead of JPEG frames for smoother motion on large
  screens.
- **Full-screen detection on more Wayland desktops** (Sway, Hyprland).

## Principles

Every feature has to keep what FlowKVM is for: sub-millisecond input path, no stuck keys, encrypted
and paired-only connections, and no setup beyond clicking Connect. Features that would add latency
to the input path run on separate connections or threads, like file transfers do.
