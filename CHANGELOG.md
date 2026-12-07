# Changelog

All notable changes are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.9.4] - 2026-12-07

### Added
- **Screens off together** (Settings → All PCs): when the PC you're using starts its screen
  saver or turns its screen off, the connected PCs turn theirs off too; with Keep awake
  together that makes one screen timer for all your PCs. A PC someone is using keeps its
  screen on.
- **Full-screen detection on Linux Wayland** (GNOME and KDE Plasma): "Stay on this PC while a
  full-screen app is in front" and "while one of these apps is in front" now work under
  Wayland. Settings → Stay on this PC → Set up installs a small GNOME Shell extension or KWin
  script that tells FlowKVM which app is in front (on GNOME, sign out and in once).
- **Notifications from other PCs and your phone**: a notification on a Linux PC, or on the
  Android phone running FlowKVM Remote (with "Let the PC control this phone" on), shows on the
  PC you're using. Windows and macOS show them; they can't send their own (Windows only lets
  Store-packaged apps read notifications, macOS doesn't at all). Settings → Notifications from
  other PCs (synced).
- **Phone or tablet as a screen** (phone page → Screen): see a PC's screen on the phone and
  use it by touch: tap to click, drag, hold for a right click, two fingers to scroll. Pick which
  screen to show. Works with Windows and Linux X11 PCs for now. For an extra screen instead of
  a copy, install a virtual display driver on the PC and pick its screen.
- **More languages**: Italian, Dutch, Polish, Japanese and Simplified Chinese.

## [0.9.3] - 2026-12-05

### Added
- **Synced settings**: options that matter across PCs stay the same on every connected PC.
  Change one on any PC and the others follow: highlight the pointer, show where the pointer
  will go, find my pointer, dim the other screens, and the shared clipboard (pictures, files).
  A PC that connects starts from the sharing PC's values. Settings marks them "Synced".
- **Use another PC's microphone** (Devices → a PC → Use its microphone on this PC): the laptop's
  or Mac's microphone streams to this PC and shows up in Zoom, Teams and other apps as a
  microphone. Needs the free VB-CABLE driver on this PC (the setting links to it). Both PCs need
  FlowKVM 0.9.3.
- **The phone is a connected device** (FlowKVM Remote app, and partly the phone's browser):
  - **Phones under Devices** on the PC, with whether each is connected, **Send files…** and
    Forget.
  - **This PC's settings on the phone** (share keyboard and mouse, stay, clipboard, two-way,
    sound, dim, find my pointer, edge labels, lock together, type on all PCs), plus Lock and
    Sleep all PCs.
  - **Clipboard both ways:** text copied on the PC lands on the phone; what you copy on the
    phone goes to the PC when you open the remote.
  - **Files both ways:** the PC sends files to the phone's Downloads; the phone sends photos and
    files to the PC.
  - **The phone as the PC's microphone and camera** (app): into VB-CABLE and OBS Virtual Camera,
    like another PC's.
  - **The PC's sound on the phone:** what the PC plays comes out of the phone.
  - **The PC's mouse and keyboard on an Android phone:** with FlowKVM Remote's control service
    on (Settings → Accessibility → FlowKVM Remote) and *Let the PC control this phone*, the
    phone joins the PC's screen arrangement: move the pointer past the edge onto it, click to
    tap, drag to swipe, scroll, and type into the focused field (Esc is Back, the Windows key
    is Home, right click is Back). iPhones don't allow apps to control them.
  - **A home screen in the app and the phone's browser**, like the desktop app's: an animated
    picture of your PCs and phone, a big Trackpad and keyboard button, quick actions (keyboard,
    send files, clipboard, lock, sleep), your devices as cards (tap one to move the pointer
    there), sound / microphone / camera / phone control as tiles, clipboard, files, and the PC's
    settings.
- **Use another PC's camera** (Devices → a PC → Use its camera on this PC): the laptop's or
  Mac's webcam shows up here as "OBS Virtual Camera" in Zoom, Teams and other apps. Needs OBS
  Studio on this PC (OBS itself doesn't have to run). Both PCs need FlowKVM 0.9.3.

### Fixed
- **A Mac's sound now reaches the other PC** without installing anything (macOS 14.2 and later):
  FlowKVM records what the Mac plays with a system audio tap (macOS asks once). Before, it
  needed a loopback device like BlackHole with the Mac's output routed through it, or nothing
  was sent.

### Changed
- **Find my pointer** is now a spotlight: every screen dims and a ring follows the pointer for
  a moment. It takes a hard, fast shake of the mouse (ordinary moving no longer sets it off),
  and tapping Ctrl no longer does it.

## [0.9.2] - 2026-12-01

### Added
- **French and Portuguese** (Settings → Language), and German and Spanish for the new settings.
- **Pre-paired fleets:** PCs given the same `fleet_code` in `policy.toml` pair with each other
  by themselves (see docs/DISTRIBUTION.md), for offices that set up many desks.
- **"Stay during full-screen apps" on macOS:** the pointer stays on a Mac while a full-screen
  app, game, video or presentation is in front (already on Windows and Linux X11).
- **Key mappings per PC** (Devices → a PC → Key mappings): keys that type as other keys on
  that PC only, for example `CapsLock=Ctrl, RightAlt=Win`.
- **Type on all PCs** (tray, Settings, Ctrl+Alt+Shift+A): everything typed on this PC is
  typed on every connected PC too, for setting up several PCs at once. Turning it off lets go
  of every key on the other PCs.
- **Clipboard history across PCs** (Home): the last 25 texts copied on any PC, with the PC
  each came from; click one to copy it again, on every PC.
- **UAC prompts and the sign-in screen on a Windows PC you control** (Settings, off by
  default): Windows shows these on a separate desktop that ordinary programs can't reach, so the
  pointer seemed stuck there. Turning this on installs a small helper service (one
  administrator prompt) that plays the other PC's mouse and keyboard there.
- **Phone remote:** a **More** panel with presentation controls (back, next, start, black
  screen, end) and a laser pointer you hold, an **air mouse** (hold and tilt the phone; in the
  app), the **clipboard** both ways, and **sending photos and files** to the PC. A **number
  pad** under Keys, **your own buttons** under Shortcuts, and **Wake** for a sleeping PC in the
  app's PC list.

## [0.9.1] - 2026-12-01

### Added
- **Dim the other screens** (Settings, off by default): this PC's screens dim a little while the
  pointer is on another PC, so it is always clear where you are.
- **Stay on this PC for chosen apps:** list apps (Settings → Stay on this PC) and the pointer
  stays on this PC while one of them is in front, like the full-screen rule. Windows, macOS and
  Linux X11.
- **Hot corners** (Settings → Hot corners): push the pointer into a corner of a screen, on
  whichever PC has it, to go to the next PC, turn "Stay on this PC" on or off, or lock.
- **Sleep, restart or shut down all PCs** from the tray (All PCs) or the Devices page, after a
  confirmation. Each PC can refuse it (Settings → Sleep and shut down with the other PCs).
- **Show where the pointer will go** (on by default): near a screen edge that leads to another
  PC, a small label with that PC's name shows at the edge before the pointer crosses.
- **Find my pointer** (on by default): tap Ctrl on its own or shake the mouse and a ring shows
  where the pointer is, on whichever PC has it.

### Changed
- **Phone remote typing is live:** letters reach the PC as you type them, not when the phone's
  keyboard closes or you press space; corrections and autocorrect are applied too. Touching the
  touchpad puts the keyboard away.
- **Copied pictures no longer show a "Sent to…" card;** they just arrive on the other PC's
  clipboard. A card still appears if sending one fails.
- **The Diagnostics page is gone;** **Save diagnostics** (in Settings, under FlowKVM) still saves
  the logs, settings and statistics in one zip for a bug report.

## [0.9.0] - 2026-12-01

### Added
- **New phone remote, the same in the browser and the FlowKVM Remote app:** a full touchpad
  with tap to click, tap and drag, two-finger tap for right click, three-finger tap for middle
  click, two-finger scrolling that glides after a flick, pinch to zoom, long press for right
  click, three- and four-finger swipes (Task View, desktop, switch apps and desktops) and a
  scroll strip along the right edge. Hold-down Left / Middle / Right buttons (left-handed
  option), Ctrl / Alt / Shift / Win that stay held for the next key (tap twice to lock),
  navigation and F-keys, shortcuts and media keys (volume, play/pause, next, previous).
- **Remote settings:** layout (Standard, Compact, Trackpad only), theme (Auto, Dark, Light),
  pointer speed and acceleration, scroll speed, natural scrolling, momentum, and switches for
  each gesture, vibration and keeping the screen on.
- **The phone's pointer crosses to the other PC at the screen edge**, like a mouse, not only
  with the PC buttons.

## [0.8.4] - 2026-12-01

### Fixed
- **Phone remote in the browser:** after the phone was accepted, the connect panel stayed on
  top of the touchpad (the phone was connected underneath). Tested end to end: connect, Accept
  on the PC, touchpad moves the pointer.
- **FlowKVM Remote app:** on Android 16 and later the app couldn't reach the PC; it now asks
  for "Nearby devices / local network" access when it opens.
- **Mac permissions shown as missing after an update** although they are on in System
  Settings: macOS ties them to the app's signature, which changes with every update of an
  unsigned build. After an update FlowKVM now clears its stale entries and asks again, and
  **Fix permissions** under "Finish setting up this PC" does the same by hand. (Without the
  permissions the Mac also couldn't be controlled, so the pointer didn't reach it.)

## [0.8.3] - 2026-12-01

### Added
- **Three- and four-finger touchpad gestures on the other PC (Windows):** while the pointer is
  on another PC, swipes and taps on a laptop's precision touchpad are sent there as the
  matching shortcuts (Task View, show desktop, switch apps, switch desktops, search,
  notifications).
- **One pointer on screen:** while the pointer is on another PC, this PC hides its own cursor
  (Windows); it comes back as soon as the pointer returns.
- The FlowKVM Remote phone app has FlowKVM's icon.

### Fixed
- **Phone remote:** accepting a phone sometimes left it waiting (a repeated request from the
  phone took the answer meant for the first one).
- **Send to:** a development build could take over the "FlowKVM (other PC)" entry, which then
  opened a console window and sent nothing; the app now always points it at itself.

## [0.8.2] - 2026-12-01

### Added
- **Phones are accepted like PCs:** no PIN any more. A phone asks to connect and this PC shows
  Accept / Decline; accepted phones connect by themselves next time and are listed (with Remove)
  under Settings → Phone remote.
- **Cancel** on the transfer progress card stops a file transfer on both PCs.
- **Laptop touchpad scrolling on the other PC:** two-finger scrolling and pinch on a precision
  touchpad now reach the PC that has the pointer (Windows sends these gestures past the usual
  input hook; FlowKVM now catches them).
- Diagnostics shows how many keys and mouse events two-way control sent and played.

### Changed
- **Big file transfers no longer make the pointer lag:** transfers are marked as background
  traffic on the network, and while you are using the mouse or keyboard they slow to about
  12 MB/s, at full speed otherwise.

### Removed
- "Run commands" (commands on events).

### Fixed
- **Phone remote couldn't be reached from a phone:** the installer now opens the phone port in
  Windows Firewall (updates do this too).

## [0.8.1] - 2026-12-01

### Added
- **FlowKVM Remote** phone app redesigned in FlowKVM's look, with shortcut keys (Copy, Paste,
  Undo, Switch app, Start) and pointer and scroll settings; Android and iPhone builds from CI.

### Changed
- **Options that work across PCs are set once, on the PC that shares its keyboard and mouse**
  (two-way control, sound, lock together, keep awake, text formatting). The PCs it controls
  follow it and show the option as set there. Two-way control now turns on and off without
  reconnecting.
- Settings search: searching for a group's name shows the whole group, and the search box no
  longer covers the page when scrolling.

### Removed
- The relay for PCs on different networks.
- The local API and the command line actions (Explorer's "Send to" keeps working).
- "Use whichever keyboard and mouse you touch" (two-way control does this better).

### Fixed
- **Phone remote:** the page didn't open (the PC sent nothing back).
- **Two-way control:** a PC could get stuck "Connected" on one side and "Connecting" on the
  other after two-way control started (most often on a Mac, while it asked for permission);
  starting capture no longer holds up the connection. A Mac without Input Monitoring
  permission now says so instead of silently not sending its keys.

## [0.8.0] - 2026-12-01

### Added
- **Relay for PCs on different networks:** home and office, or a laptop anywhere. Both PCs
  connect out to a relay server, so no router settings are needed, and their connection stays
  end-to-end encrypted (the relay only passes encrypted bytes along). Settings → Network → PCs
  on other networks. Run your own with `flowkvm-relay` (a small program and a Docker image; see
  docs/RELAY.md).
- **Options that work across PCs stay in step:** turning on two-way control, lock together,
  keep awake together, sound follows the pointer, use whichever keyboard you touch or keep text
  formatting on one PC turns it on on the connected PCs too (a “Both PCs” tag marks them; can be
  turned off).
- **Find a setting:** a search box at the top of Settings, an icon on every option, and the
  options regrouped (moving between PCs, working across PCs, clipboard and files, sound and
  controllers, phone and automation).
- **Sound follows the pointer on Mac and Linux:** Linux plays and sends sound through
  PulseAudio or PipeWire; a Mac plays other PCs' sound, and sends its own through a loopback
  device such as BlackHole.
- **Game controllers from every system:** controllers connected to a Mac or Linux PC can now be
  used on other PCs (Xbox, PlayStation and most others), and **Set up** installs what playing
  them needs with one click (the ViGEmBus driver on Windows, checked against its publisher's
  signature; controller access on Linux).
- **Phone remote:** a QR code to scan instead of typing the address, step-by-step instructions,
  and clear messages on the phone for a wrong PIN, too many tries or an unreachable PC.
- **FlowKVM Remote phone app** (source in `apps/mobile`, Android and iPhone): remembers your PCs
  and reconnects by itself.
- **Local API:** the address and token are shown in Settings (show, copy, make a new one) with
  ready-to-copy examples; actions also work as plain links (Stream Deck “Website” actions).
- **Run commands:** a **Test** button shows whether a command works and what it printed, plus
  example commands to start from.
- Battery and Wi-Fi of each PC as icons.

### Changed
- **Keep awake together:** turning it on on one PC is enough, and a screen that already turned
  off now comes back as soon as you move the mouse on any connected PC.
- **Large files:** files you send, drag across or paste are never held back by the size limit
  (it now only applies to pictures and other things sent the moment they are copied).
- Arrangements per network ignore VPN and virtual machine adapters when telling networks apart.

### Fixed
- **Two-way control:** the pointer stuttered or barely moved when the other PC's mouse came
  over while this PC's pointer was elsewhere; each PC now hands its pointer back at once.
- **Phone remote:** after making a new PIN the phone couldn't connect until FlowKVM restarted.
- **Drop zone** appeared when holding the mouse button against an edge without dragging files;
  it now shows only while files are dragged over it.
- **Show files** after a file was sent opened the wrong folder (it now shows the file in
  Downloads or your chosen folder).
- Commands with quotes in them didn't run correctly on Windows.

## [0.7.0] - 2026-12-01

### Added
- **Switch PCs with the keyboard:** Ctrl+Alt+1, Ctrl+Alt+2, … jump straight to a PC, numbered
  left to right as they are arranged (number pad digits work too). The keys can be changed or
  turned off in Settings. The tray menu has the same list under **Switch to**, and each connected
  PC has a **Switch here** button under Devices.
- **Stay on this PC:** screen edges stop switching PCs (shortcuts still do), for games or precise
  work. Turn it on from the sidebar, the tray menu or Ctrl+Alt+Shift+S. Optionally on by itself
  while a full-screen game, video or presentation is in front (Windows).
- **Fewer accidental switches:** choose what it takes to cross to another PC: reaching the edge
  (as before), pushing past it, resting against it for a moment, or holding Ctrl, Alt, Shift or
  Win. Each PC can have its own rule.
- **Per-PC pointer and scroll settings:** pointer speed, scroll speed and reverse scrolling for
  each PC this one controls (Devices → the PC).
- **Tray shows who has the pointer:** a green dot on the tray icon while another PC has it (an
  amber dot while staying on this PC), and the tooltip names the PC.
- **Battery, Wi-Fi and latency of each PC:** a laptop's battery level and Wi-Fi signal show on
  Home and under Devices, next to the network round trip.
- **Lock together:** locking one PC (Win+L) locks the connected PCs too (optional, in Settings).
  Moving the pointer onto a PC whose screen went to sleep wakes the screen.
- **Wake a sleeping PC:** a **Wake** button for paired PCs that are asleep (Wake-on-LAN). FlowKVM
  learns each PC's network adapter while they are connected.
- **Use whichever keyboard and mouse you touch:** when this PC is controlled by another one,
  using its own keyboard or mouse makes it the one that shares (the PCs swap in about a second).
  Optional; Windows and macOS.
- **Send files to the other PC from Explorer:** right-click files → Send to → FlowKVM (other PC).
  They are saved in Downloads on the other PC (or the folder you choose) without touching its
  clipboard. Also from the command line: `FlowKVM --send <files>`.
- **Choose where received files go:** Settings → Clipboard → Received files.
- **Formatted text:** bold, links and tables copied from a browser or Word keep their look on the
  other PC (copy from Windows; Windows, macOS and Linux receive it).
- **Diagnostics in one click:** Settings → About or Diagnostics → Save diagnostics makes a zip
  with the logs, settings (no keys) and connection statistics for a bug report.
- **Command line actions** for scripts, Stream Deck or AutoHotkey: `FlowKVM --switch 2`,
  `--switch "Laptop"`, `--stay on|off|toggle`, `--wake "Laptop"`, `--send-to "Laptop" <files>`.
- Diagnostics shows how this PC captures and injects input (hooks, event tap, X11 or uinput).

- **Both keyboards and mice work both ways:** the PC being controlled can move its own pointer
  across to the PC that shares, and its keyboard and mouse then work there, without swapping
  (turn it on on both PCs).
- **Drag files across the screen edge:** drag files against an edge that leads to another PC and
  a drop zone appears there; drop them to send them to that PC.
- **Linux under Wayland can control other PCs** (beta): through the InputCapture portal and libei
  (GNOME 46+, KDE Plasma 6.1+). The desktop asks once to allow it.
- **Phone remote:** a phone's browser becomes a touchpad and keyboard for whichever PC has the
  pointer, and switches PCs. Off by default; protected by a PIN (Settings → Phone remote).
- **Across networks:** connect manually by name as well as by address (for example a Tailscale
  name, or `name:port` with port forwarding).
- **Game controllers follow the pointer:** Xbox-compatible controllers on a Windows PC work on the
  PC that has the pointer (Windows with the free ViGEmBus driver, or Linux).
- **Sound follows the pointer** (Windows): while one PC controls another, what the other plays
  comes out of this PC's speakers, over the encrypted file connection.
- **Arrangements per network:** save the arrangement for "home" and "office"; FlowKVM uses the
  right one by itself on each network.
- **Keep awake together:** while you use one PC, the connected ones don't sleep or turn their
  screens off.
- **Run commands on events** (plugins): when the pointer moves to another PC, a PC connects or
  disconnects, or this PC locks or unlocks.
- **Local API** for Stream Deck and scripts: `http://127.0.0.1:47809` with a token (off by
  default): status, switch, stay, wake.
- **Managed settings:** administrators can force settings with `policy.toml` (and block connecting
  new PCs); an **MSI installer** is published next to the setup program.
- **German and Spanish** (Settings → Language).
- Formatted text is also sent from Mac and Linux; "Stay on this PC in full-screen apps" works on
  Linux X11 too.

### Changed
- Keyboard and screen reader use: the page list works with the arrow keys, screens in the
  arrangement move with the arrow keys (Shift for bigger steps), crossings toggle with Enter or
  Space, and focus and borders stay visible in Windows high contrast themes.
- The folder buttons open the file manager on macOS and Linux too.

### Compatibility
- The new features need 0.7 on both PCs; older versions keep working with everything they
  already supported.

## [0.6.0] - 2026-11-30

### Added
- **Files copy when you paste, not when you copy.** Copying files or folders on one PC only
  tells the other PC what is available. On Windows they appear on its clipboard right away, and
  pressing Ctrl+V in Explorer pulls each file straight from the other PC into the folder you
  paste in (Explorer shows its own progress too). Nothing is sent if you never paste, and the
  files are not kept in a temporary folder. Copying something else makes the old files
  unavailable. Needs 0.6 on both PCs; a Mac or Linux PC receiving files still fetches them at once.
- **Transfer progress outside the app:** a small panel at the bottom-right of the screen shows
  pictures and files moving, on both PCs, even when the FlowKVM window is closed. It never takes
  the keyboard focus.

### Changed
- Copied text reaches the other PC faster (within about a tenth of a second): Macs check the
  clipboard every 100 ms instead of 300 ms, Linux every 250 ms, and the settle delay is 50 ms at most.

## [0.5.1] - 2026-11-30

### Fixed
- Crossing to another PC only worked when the pointer happened to land on the very last pixel
  of the screen; a normal, quick push past the edge did nothing. Windows reports the pointer
  past the edge before clipping it; FlowKVM now uses that.
- The pointer could bounce straight back about 50 ms after crossing: the small backward twitch
  of a mouse when the hand stops counted as going home. Right after a switch, going back now
  needs a deliberate move.
- **Swap** started on the PC being controlled could unpair the two PCs ("removed this PC"). Both
  PCs now drop the connection before changing roles, and a PC only forgets a pairing when the
  other one keeps refusing it for a while.
- Screen layout: a crossing could show as turned off "by itself" when a screen was moved
  against an edge that had been turned off in an older arrangement. Only crossings turned off
  as a pair stay off; leftovers are cleaned up the next time you Apply.

### Changed
- "Looking for PCs" searches for 15 seconds, then shows what it found and a **Look again**
  button. PCs that start FlowKVM later still appear by themselves.

## [0.5.0] - 2026-11-30

### Added
- **Arrange each screen on its own.** In Screen layout, drag one screen of another PC to put it
  anywhere (for example a Mac's two screens on both sides of this PC), or drag the PC's name to
  move all its screens. The pointer moves between that PC's screens the way they are arranged.
- Screens are shown and crossed in real pixels, so a Mac's Retina screen has its true size next
  to a Windows screen and the pointer keeps the same speed on every screen.
- **Reach screens across gaps** (Screen layout): moving off an edge also reaches the nearest
  screen that lines up with it further away, such as a laptop below two monitors that only
  touches one of them.
- **Pointer highlight**: a brief ring shows where the pointer is when it arrives on a PC
  (Settings → Keyboard and mouse → Highlight the pointer).
- **Swap** (Home, or the PC's menu in Devices): reverse who controls whom in one click. Both PCs
  switch roles and reconnect; the pairing stays. Needs 0.5 on both PCs.

### Changed
- Lower and steadier latency over Wi-Fi: FlowKVM's packets are marked as interactive (sent from
  Wi-Fi's priority queue), a PC being controlled keeps its Wi-Fi radio awake while in use, and
  after a network hiccup the pointer jumps to where it should be instead of replaying old moves.

### Fixed
- With a Mac sharing its keyboard and mouse, the pointer could bounce straight back from the
  other PC. The Mac now reads mouse movement directly while another PC has control.
- After a disconnect on one PC, the other no longer shows "Connecting…" forever; it shows
  "Disconnected". Disconnecting on the PC that shares its keyboard also keeps the other one
  disconnected instead of reconnecting at once.

## [0.4.1] - 2026-11-30

### Fixed
- macOS: FlowKVM quit at launch. Its data folder was relative to the folder it was started in,
  which is the read-only `/` for apps opened from Finder. Data now lives in
  `~/Library/Application Support/FlowKVM` on macOS and `~/.config/flowkvm` on Linux.
- If FlowKVM can't start, it now says why (and where its data folder is) instead of crashing.

## [0.4.0] - 2026-11-30

### Added
- **macOS and Linux.** A Mac can control other PCs and be controlled; so can a Linux PC on X11.
  Under Wayland a Linux PC can be controlled (through a virtual input device) but can't yet
  control others. Mac builds are a universal app (`.dmg`); Linux gets a `.deb` (sets up
  `/dev/uinput` access) and an AppImage. One release now contains all three systems.
- Home shows a **Finish setting up this PC** checklist when the system still needs a permission
  (macOS Accessibility and Input Monitoring, Linux uinput), with buttons to the right settings.
- **Add a PC** gives Mac and Linux visitors the right download and setup steps.
- Pairing keys are encrypted at rest on macOS and Linux too (ChaCha20-Poly1305, key file only the
  user can read).
- **Protocol 2, the groundwork for macOS and Linux.** Keys travel as physical-key codes (USB HID)
  instead of Windows codes, so any OS can type them with its own keyboard layout. PCs on 0.4 and
  PCs on 0.3 still connect: they agree on protocol 1 and keys are converted on the way.
- Caps Lock, Num Lock and Scroll Lock follow you: the PC you move to switches its lock keys to
  match this one.
- Settings → Keyboard and mouse → **Ctrl and Cmd on a Mac**: swap Ctrl and Cmd when controlling a
  Mac (on by default), so Ctrl+C here is Cmd+C there.
- Each PC tells the other which OS it runs and what it can do, so the app can explain problems
  such as a missing macOS permission.

### Changed
- When control returns, held modifier keys are released after the other keys, so no stray
  shortcut fires on the other PC.
- AltGr no longer forwards Windows' extra Left Ctrl; the receiving PC produces AltGr itself.

### Fixed
- A picture or file the other PC refused (over its size limit) no longer shows as sent when it
  was small enough to go out before the refusal arrived.

## [0.3.1] - 2026-11-29

### Added
- Published beyond GitHub: a website (https://fabwaseem.github.io/flowkvm/), a Scoop bucket in
  this repository, winget (`AnjumLabs.FlowKVM`, first version in review) and a Chocolatey package.
  CI publishes every release to all of them; see docs/DISTRIBUTION.md.

### Changed
- Scoop installs leave updates to `scoop update flowkvm` instead of installing a second copy.
- Publisher is now Anjum Labs (by fabwaseem, https://fabwaseem.com) in the installer, Windows'
  installed-apps list and every package.

## [0.3.0] - 2026-11-29

### Added
- **Shared clipboard for pictures and files**: copy a screenshot, a picture or files and folders in
  Explorer on one PC, press Ctrl+V on the other. Pictures keep transparency and also paste into
  apps that only understand bitmaps; spreadsheets keep both the picture and the text. Files stream
  in the background on a second encrypted connection (input never waits), with progress in the
  corner, a size limit (default 1 GB) and a "Show files" shortcut. Settings → Clipboard turns
  pictures and files on or off. Needs 0.3+ on both PCs; text keeps working with older versions.
- **Add a PC**: install FlowKVM on another PC from this one. The dialog shows a short link; the
  other PC opens it in any browser and downloads the installer straight from this PC (no internet
  needed). The dialog follows the download and offers **Connect** as soon as FlowKVM runs there.
  The installer now keeps a copy of itself next to the app for this, and opens TCP 47802 (private
  networks only) in Windows Firewall.

### Changed
- Connecting needs no code any more: the other PC shows **Accept / Decline** and one click
  connects. Pairing is bound to each PC's certificate, and both dialogs show the same six-digit
  security number to compare.
- Declining a connection is shown on the PC that asked, right away.

## [0.2.1] - 2026-11-29

### Changed
- Updates download in the background and verify before offering **Restart to update** (in the
  window, the sidebar, the tray and a Windows notification); "What's new" is shown after the
  restart. Checks run soon after start, every 2 hours and when the window is opened, retry after
  network errors, and time out instead of hanging.

### Fixed
- Forgetting a PC now removes the pairing on both PCs. A PC that is no longer recognised stops
  reconnecting instead of filling the other PC with "Rejected unpaired device" notifications, and
  that notification is limited to once per address every 10 minutes.

## [0.2.0] - 2026-11-29

### Added
- Automatic connection flow: every PC lists the others on the network (Home → Connect a PC).
  Click **Connect**, choose whose keyboard and mouse to use, and type the code that appears on the
  other PC. No host/client role to set up: roles are assigned, and switched, automatically.
- The other PC is prompted by itself (window comes to the front) when someone connects to it; a PC
  can also ask another to share its keyboard and mouse.
- Desktop or laptop detection, shown with matching device artwork.
- `flowkvmd` interactive commands: `nearby`, `connect`, `accept`, `decline`, `cancel`, `status`.
- `scripts/dev.ps1` and `scripts/peer.ps1` to run and test the app next to an installed copy.

### Changed
- New desktop UI in the Windows 11 style: Mica window backdrop, navigation pane, settings cards
  that apply immediately (no Save button), light and dark themes following Windows, a live
  connection view on Home, and a code entry that accepts typing and pasting.
- Discovery beacons v2 (role, device kind, invites). Hosts still send v1 beacons for 0.1 clients.
- Manual pairing (Devices → Advanced → Connect manually) also switches roles automatically.
- Every push to `main` that passes CI is released automatically (next patch version unless the
  version was bumped); no tags or separate release step.

## [0.1.0] - 2026-11-29

First public release.

### Added
- Rust input engine: low-level hooks, `SendInput` injection, multi-monitor edge switching,
  ownership-at-press routing, watchdog and release-all on every disconnect path.
- TLS 1.3 transport with SPAKE2 pairing and HMAC authentication; DPAPI-protected secrets.
- Tauri desktop app: dashboard, screen arrangement editor, devices, diagnostics, settings, tray.
- Wi-Fi low-latency mode and power-throttling opt-out.
- Automatic updates: installed copies check GitHub Releases, verify the signature and install
  new versions from Settings → Updates or the tray.
- "Bridge" logo and wordmark: app icon (with a small-size cut for 16–48 px), sidebar lockup,
  favicon; brand guidelines in docs/BRAND.md.
- `flowkvmd` headless daemon, `flowkvm-bench` and `flowkvm-protocol-test` tools.
- Continuous integration and automatic signed releases; MIT license, contributing guide,
  security policy, issue templates.
